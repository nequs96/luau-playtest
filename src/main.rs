use luau_playtest::runs::{Row, play, players, seeds, threads};
use luau_playtest::stats::{Paired, mean, quantile};
use luau_playtest::{Result, Settings, Sim, Sources, check, suites};
use std::cell::RefCell;
use std::io::Write;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

const HELP: &str = "playtest: whole runs of a Luau game without the game, on its real rules

  playtest init                          a playtest.toml and a first simulated player to fill in
  playtest run <module> [options]        many runs; per number: median, slowest and fastest tenth
  playtest compare <module> [options]    the same seeds before and after a change, pair by pair, and whether the difference is clear
  playtest script <module> [args ..]     runs a module as a program: `...` are the args, `print` goes to the terminal
  playtest test [name ..] [options]      unit tests (*.test.luau)
  playtest check [name ..] [--write]     commands of [check] in playtest.toml against golden/

run, compare:  --seeds 1-32   --who average,beginner   --json <file>   -j <threads>
run, compare, script:
  --set shared/TowerConfig.archer.price=120      another number, as often as you like; `old` is the value of before: --set shared/WaveConfig.3.count=old*1.2
  --at <commit>                                  the game as it was in a git commit (compare: the side `before`)
test:  -j <threads>   --changed (only suites that read something that changed)   --for <file> (only suites that read it)
all:   --dir <folder with playtest.toml>  (else: this folder or the nearest one above)";

struct Args {
    rest: Vec<String>,
}

impl Args {
    fn take(&mut self, flag: &str) -> Result<Option<String>> {
        let Some(at) = self.rest.iter().position(|a| a == flag) else { return Ok(None) };
        self.rest.remove(at);
        if at < self.rest.len() { Ok(Some(self.rest.remove(at))) } else { Err(format!("{flag}: what?").into()) }
    }
    fn all(&mut self, flag: &str) -> Result<Vec<String>> {
        let mut out = Vec::new();
        while let Some(value) = self.take(flag)? {
            out.push(value);
        }
        Ok(out)
    }
    fn has(&mut self, flag: &str) -> bool {
        let at = self.rest.iter().position(|a| a == flag);
        at.map(|at| self.rest.remove(at)).is_some()
    }
}

fn main() {
    match command() {
        Ok(true) => {}
        Ok(false) => std::process::exit(1),
        Err(e) => {
            let _ = std::io::stdout().flush();
            eprintln!("playtest: {e}");
            std::process::exit(2);
        }
    }
}

/// False: it ran, and the answer is no (a red test, another output).
fn command() -> Result<bool> {
    let mut args = Args { rest: std::env::args().skip(1).collect() };
    let dir = args.take("--dir")?.map_or(std::env::current_dir()?, PathBuf::from);
    if args.rest.is_empty() || args.has("--help") || args.has("-h") || args.rest[0] == "help" {
        println!("{HELP}");
        return Ok(true);
    }
    let name = args.rest.remove(0);
    match name.as_str() {
        "init" => init(&dir),
        "run" | "compare" => many(&name, args, &Settings::find(&dir)?),
        "script" => script(args, &Settings::find(&dir)?),
        "test" => suites::command(&Settings::find(&dir)?, &args.rest),
        "check" => {
            let write = args.has("--write");
            check::check(&Settings::find(&dir)?, &args.rest, write)
        }
        _ => Err(format!("no command {name}; `playtest help` lists them").into()),
    }
}

fn changed(settings: &Settings, at: Option<&str>, sets: &[String]) -> Result<Arc<Sources>> {
    let mut sources = Sources::load(settings, at)?;
    for set in sets {
        sources.set(set)?;
    }
    Ok(Arc::new(sources))
}

fn module(args: &mut Args) -> Result<String> {
    if args.rest.is_empty() {
        return Err("which module? For example: playtest run sim/player".into());
    }
    Ok(args.rest.remove(0).trim_start_matches('@').into())
}

fn script(mut args: Args, settings: &Settings) -> Result<bool> {
    let (sets, at) = (args.all("--set")?, args.take("--at")?);
    let module = module(&mut args)?;
    let out = Rc::new(RefCell::new(std::io::BufWriter::new(std::io::stdout())));
    let result = Sim::new(changed(settings, at.as_deref(), &sets)?, out.clone())?.script(&module, &args.rest);
    out.borrow_mut().flush()?;
    result.map(|()| true).map_err(Into::into)
}

fn many(command: &str, mut args: Args, settings: &Settings) -> Result<bool> {
    let (sets, at, json) = (args.all("--set")?, args.take("--at")?, args.take("--json")?);
    let seeds = seeds(&args.take("--seeds")?.unwrap_or("1-32".into()))?;
    let threads = args.take("-j")?.map_or(Ok(threads()), |n| n.parse()).map_err(|_| "-j: how many threads?")?;
    let who = args.take("--who")?;
    let module = module(&mut args)?;
    if let Some(extra) = args.rest.first() {
        return Err(format!("what is {extra}? `playtest help` lists the options").into());
    }
    let comparing = command == "compare";
    let games = if comparing {
        if sets.is_empty() && at.is_none() {
            return Err("compare: with what? --set changes a number, --at <commit> is the game before your changes".into());
        }
        vec![changed(settings, at.as_deref(), &[])?, changed(settings, None, &sets)?]
    } else {
        vec![changed(settings, at.as_deref(), &sets)?]
    };
    let who: Vec<String> = who.map_or_else(|| players(&games[0], &module), |text| Ok(text.split(',').map(String::from).collect()))?;
    let rows = play(&games, &module, &who, &seeds, threads, settings.reuse)?;
    if let Some(file) = json {
        let line = |r: &Row| {
            let values: serde_json::Map<_, _> = r.values.iter().map(|(k, v)| (k.clone(), serde_json::json!(v))).collect();
            let side = if comparing { ["before", "after"][r.game] } else { "run" };
            format!("{}\n", serde_json::json!({ "game": side, "who": r.who, "seed": r.seed, "values": values }))
        };
        std::fs::write(&file, rows.iter().map(line).collect::<String>()).map_err(|e| format!("{file}: {e}"))?;
    }
    for name in &who {
        let of = |game: usize| rows.iter().filter(|r| r.game == game && r.who == *name).collect::<Vec<_>>();
        let first = of(0);
        println!("{name}, {} runs", seeds.len());
        if comparing { compare(&first, &of(1)) } else { summary(&first) }
    }
    Ok(true)
}

/// The names of the numbers in the order in which they first appear.
fn names(rows: &[&Row]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (name, _) in rows.iter().flat_map(|r| &r.values) {
        if !out.contains(name) {
            out.push(name.clone());
        }
    }
    out
}

fn value(row: &Row, name: &str) -> Option<f64> {
    row.values.iter().find(|(n, _)| n == name).map(|(_, v)| *v)
}

fn short(v: f64) -> String {
    let digits = if v == v.trunc() && v.abs() < 1e15 {
        0
    } else if v.abs() < 10.0 {
        2
    } else {
        1
    };
    let text = format!("{v:.digits$}");
    if text.trim_start_matches('-').chars().all(|c| c == '0' || c == '.') { "0".into() } else { text }
}

fn summary(rows: &[&Row]) {
    println!("  {:24}{:>10}{:>10}{:>10}{:>10}{:>10}{:>8}", "", "lowest", "p10", "median", "p90", "highest", "runs");
    for name in names(rows) {
        let v: Vec<f64> = rows.iter().filter_map(|r| value(r, &name)).collect();
        let q = |q| short(quantile(&v, q));
        println!("  {name:24}{:>10}{:>10}{:>10}{:>10}{:>10}{:>8}", q(0.0), q(0.1), q(0.5), q(0.9), q(1.0), v.len());
    }
}

fn compare(before: &[&Row], after: &[&Row]) {
    println!("  {:24}{:>10}{:>10}{:>10}{:>10}  ", "mean", "before", "after", "change", "+-");
    for name in names(before) {
        // Only seeds that have the number on both sides.
        let both: (Vec<f64>, Vec<f64>) = before.iter().zip(after).filter_map(|(b, a)| Some((value(b, &name)?, value(a, &name)?))).unzip();
        let pair = Paired::of(&both.0, &both.1);
        let verdict = match pair.seeds_needed {
            _ if pair.is_clear(both.0.len()) => "clear".into(),
            None => "no change".into(),
            Some(n) if n > 10_000 => "not clear: as good as no change".into(),
            Some(n) if both.0.len() < 8 => format!("too few seeds (at least {n})"),
            Some(n) => format!("not clear: a change of this size needs about {n} seeds"),
        };
        println!("  {name:24}{:>10}{:>10}{:>10}{:>10}  {verdict}", short(mean(&both.0)), short(mean(&both.1)), short(pair.change), short(pair.margin));
    }
}

fn init(dir: &std::path::Path) -> Result<bool> {
    for (file, text) in [(luau_playtest::settings::FILE, include_str!("templates/playtest.toml")), ("playtest/player.luau", include_str!("templates/player.luau"))] {
        let file = dir.join(file);
        if file.exists() {
            println!("there already: {}", file.display());
            continue;
        }
        file.parent().map(std::fs::create_dir_all).transpose()?;
        std::fs::write(&file, text)?;
        println!("written: {}", file.display());
    }
    println!("Now: folders in playtest.toml, the player in playtest/player.luau, then `playtest run sim/player`");
    Ok(true)
}
