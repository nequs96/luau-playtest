//! `playtest test`: suites by name (`prices` = `prices.test.luau`) or file; none = all.
use super::memory::Memory;
use crate::{Result, Settings};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// True when every test passed.
pub fn command(settings: &Settings, args: &[String]) -> Result<bool> {
    let (mut names, mut threads, mut jit, mut changed, mut files) = (Vec::new(), crate::runs::threads(), true, false, Vec::new());
    let mut args = args.iter().cloned();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-j" => threads = args.next().and_then(|n| n.parse().ok()).ok_or("-j: how many threads?")?,
            "--no-jit" => jit = false,
            "--changed" => changed = true,
            "--for" => files.extend(args.next()),
            _ => names.push(arg),
        }
    }
    let root = &settings.root;
    let memory = Memory::open(root);
    let mut found = Vec::new();
    for folder in &settings.tests {
        let folder = root.join(folder);
        let entries = std::fs::read_dir(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        found.extend(entries.flatten().map(|e| e.path()).filter(|p| p.to_string_lossy().ends_with(".test.luau")));
    }
    let short = |file: &str| file.rsplit(['/', '\\']).next().unwrap_or_default().replace(".test.luau", "");
    if names.is_empty() {
        names = found.iter().map(|p| short(&p.to_string_lossy())).collect();
    }
    let file_of = |suite: &str| -> PathBuf {
        let known = found.iter().find(|p| short(&p.to_string_lossy()) == suite);
        known.cloned().unwrap_or_else(|| root.join(suite))
    };
    if !files.is_empty() {
        names.retain(|n| files.iter().any(|f| memory.reads(&short(n), f)));
    }
    let asked = names.len();
    // Longest first: no thread ends up alone with a long one.
    names.sort_by(|a, b| memory.seconds(&short(b)).total_cmp(&memory.seconds(&short(a))).then(a.cmp(b)));
    let (cache, next, bad, print, before) = (Arc::default(), AtomicUsize::new(0), AtomicUsize::new(0), Mutex::new(()), AtomicUsize::new(0));
    let show = |name: &str, result: &Value, how: &str| {
        let _one_at_a_time = print.lock().unwrap();
        let failed = result["failed"].as_array().map_or(&[][..], |f| f);
        println!("{name}: {} passed, {} failed, {how}", result["passed"], failed.len());
        for row in failed {
            let text = row[1].as_str().unwrap_or_default();
            println!("  FAIL {}: {}", row[0].as_str().unwrap_or_default(), text.lines().take(3).collect::<Vec<_>>().join(" / "));
        }
        bad.fetch_add(failed.len(), Ordering::Relaxed);
    };
    std::thread::scope(|scope| {
        for _ in 0..threads {
            // Deep recursion of a suite needs more than the 2 MB a thread gets.
            let work = || {
                while let Some(suite) = names.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let name = short(suite);
                    if changed && let Some(row) = memory.find(root, &name) {
                        before.fetch_add(1, Ordering::Relaxed);
                        if row["result"]["failed"].as_array().is_some_and(|f| !f.is_empty()) {
                            show(&name, &row["result"], "as before, nothing it reads has changed");
                        }
                        continue;
                    }
                    let file = file_of(suite);
                    let begun = std::time::Instant::now();
                    match super::run(settings, &file, &cache, jit, None) {
                        Ok(r) => {
                            let seconds = begun.elapsed().as_secs_f64();
                            let result = json!({ "passed": r.passed, "failed": r.failed, "seconds": seconds });
                            show(&name, &result, &format!("{seconds:.2} s, {:.0} MB", r.megabytes));
                            memory.keep(&name, r.look, result);
                        }
                        Err(e) => {
                            println!("{name}: {e}");
                            bad.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                }
            };
            std::thread::Builder::new().stack_size(64 << 20).spawn_scoped(scope, work).expect("a thread");
        }
    });
    if changed {
        println!("{} of {asked} suites as before: nothing they read has changed", before.into_inner());
    }
    Ok(bad.into_inner() == 0)
}
