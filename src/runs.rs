//! Whole runs of a simulated player: one module that returns `{ run = function(seed, who) -> { minutes = .., .. } }`, many seeds and players, several cores.
use crate::{Result, Sim, Sources};
use mlua::{Function, Table, Value};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// One run: what the module's `run` returned, by name, in the order of its `columns`.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// Which of the games given to `play`.
    pub game: usize,
    pub who: String,
    pub seed: u64,
    pub values: Vec<(String, f64)>,
}

/// Free cores: two stay for whatever else the computer does.
pub fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, |n| n.get().saturating_sub(2).max(1))
}

/// "7", "1-32", "1-8,100-120".
pub fn seeds(text: &str) -> Result<Vec<u64>> {
    let mut out = Vec::new();
    for part in text.split(',') {
        let (first, last) = part.split_once('-').unwrap_or((part, part));
        let number = |t: &str| t.trim().parse::<u64>().map_err(|_| format!("--seeds {text}: expected something like 1-32"));
        out.extend(number(first)?..=number(last)?);
    }
    if out.is_empty() { Err(format!("--seeds {text}: no seed").into()) } else { Ok(out) }
}

/// Every seed with every kind of player in every game, in that order whatever the number of threads. An engine of its own for each run, unless `reuse`.
pub fn play(games: &[Arc<Sources>], module: &str, who: &[String], seeds: &[u64], threads: usize, reuse: bool) -> Result<Vec<Row>> {
    let mut jobs = Vec::new();
    for game in 0..games.len() {
        for name in who {
            jobs.extend(seeds.iter().map(|seed| (game, name.clone(), *seed)));
        }
    }
    let (next, stop) = (AtomicUsize::new(0), AtomicBool::new(false));
    let done: Vec<Mutex<Option<Result<Row>>>> = jobs.iter().map(|_| Mutex::new(None)).collect();
    std::thread::scope(|scope| {
        for _ in 0..threads.clamp(1, jobs.len().max(1)) {
            let work = || {
                let mut engines: HashMap<usize, Sim> = HashMap::new();
                while !stop.load(Ordering::Relaxed) {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some((game, name, seed)) = jobs.get(i) else { break };
                    let result = one(&games[*game], engines.get(game).cloned(), module, name, *seed).map(|(sim, values)| {
                        if reuse {
                            engines.insert(*game, sim);
                        }
                        Row { game: *game, who: name.clone(), seed: *seed, values }
                    });
                    if result.is_err() {
                        stop.store(true, Ordering::Relaxed);
                    }
                    *done[i].lock().unwrap() = Some(result);
                }
            };
            // A simulated player may call itself deeper than the 2 MB of a usual thread allow.
            std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(scope, work).expect("a thread");
        }
    });
    let mut rows = Vec::with_capacity(jobs.len());
    let mut done: Vec<_> = done.into_iter().map(|cell| cell.into_inner().unwrap()).collect();
    if let Some(at) = done.iter().position(|r| matches!(r, Some(Err(_)))) {
        return Err(done.swap_remove(at).unwrap().unwrap_err());
    }
    for row in done {
        rows.push(row.ok_or("a run is missing")??);
    }
    Ok(rows)
}

fn one(game: &Arc<Sources>, engine: Option<Sim>, module: &str, who: &str, seed: u64) -> Result<(Sim, Vec<(String, f64)>)> {
    let sim = match engine {
        Some(sim) => sim,
        None => Sim::new(game.clone(), Rc::new(RefCell::new(std::io::stderr())))?,
    };
    // `math.random` in a rule: the same numbers for the same seed.
    sim.lua.globals().get::<Table>("math")?.get::<Function>("randomseed")?.call::<()>(seed)?;
    let table: Table = sim.require(module).map_err(|e| format!("{module}: {e}"))?.as_table().cloned().ok_or_else(|| format!("{module} returns no table"))?;
    let run: Function = table.get("run").map_err(|_| format!("{module} has no function `run`"))?;
    let result: Table = run.call((seed, who)).map_err(|e| format!("{module}, seed {seed}, {who}: {e}"))?;
    let mut values = Vec::new();
    for pair in result.pairs::<String, Value>() {
        let (name, value) = pair.map_err(|e| format!("{module}: `run` returns names with numbers: {e}"))?;
        let number = match value {
            Value::Boolean(b) => f64::from(u8::from(b)),
            other => other.as_f64().or_else(|| other.as_i64().map(|i| i as f64)).ok_or_else(|| format!("{module}: `run` gave a {} for {name}", other.type_name()))?,
        };
        values.push((name, number));
    }
    let columns: Vec<String> = table.get::<Option<Vec<String>>>("columns")?.unwrap_or_default();
    let place = |name: &String| columns.iter().position(|c| c == name).unwrap_or(columns.len());
    values.sort_by(|a, b| place(&a.0).cmp(&place(&b.0)).then_with(|| a.0.cmp(&b.0)));
    Ok((sim, values))
}

/// The kinds of player of the module: its field `players`, a list of names; without it one, "player".
pub fn players(game: &Arc<Sources>, module: &str) -> Result<Vec<String>> {
    let sim = Sim::new(game.clone(), Rc::new(RefCell::new(std::io::stderr())))?;
    let table = sim.require(module)?.as_table().cloned().ok_or_else(|| format!("{module} returns no table"))?;
    Ok(table.get::<Option<Vec<String>>>("players")?.unwrap_or_else(|| vec!["player".into()]))
}
