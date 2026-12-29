//! `playtest check`: commands of [check] against the texts they gave when somebody last looked at them.
use crate::{Result, Settings};
use std::process::Command;

/// Plays the commands (all, or those with these names) and compares; `write` keeps what they say now. True when nothing differs.
pub fn check(settings: &Settings, names: &[String], write: bool) -> Result<bool> {
    let folder = settings.root.join("golden");
    if let Some(unknown) = names.iter().find(|n| !settings.checks.iter().any(|(name, _)| name == *n)) {
        return Err(format!("no [check] with the name {unknown}").into());
    }
    let mut good = true;
    for (name, command) in settings.checks.iter().filter(|(name, _)| names.is_empty() || names.contains(name)) {
        let done = Command::new(std::env::current_exe()?).args(command.split_whitespace()).current_dir(&settings.root).output()?;
        if !done.status.success() {
            return Err(format!("{name}: playtest {command}\n{}", String::from_utf8_lossy(&done.stderr)).into());
        }
        let now = String::from_utf8_lossy(&done.stdout).replace("\r\n", "\n");
        let file = folder.join(format!("{name}.txt"));
        if write {
            std::fs::create_dir_all(&folder)?;
            std::fs::write(&file, &now)?;
            println!("written    {name}");
            continue;
        }
        let was = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e} (playtest check --write makes it)", file.display()))?.replace("\r\n", "\n");
        if was == now {
            println!("same       {name}");
            continue;
        }
        good = false;
        println!("DIFFERENT  {name}");
        let (mut a, mut b) = (was.lines(), now.lines());
        for line in 1.. {
            match (a.next(), b.next()) {
                (None, None) => break,
                (x, y) if x == y => {}
                (x, y) => {
                    println!("  line {line} was: {}\n  line {line} now: {}", x.unwrap_or("(nothing)"), y.unwrap_or("(nothing)"));
                    break;
                }
            }
        }
    }
    Ok(good)
}
