//! A folder of a git commit, read into memory through the `git` program.
use crate::Result;
use std::path::Path;
use std::process::Command;

/// Every `.luau` below `folder` (seen from `here`, a folder of the repository) as (path below it without the ending, text).
pub fn read(here: &Path, commit: &str, folder: &str) -> Result<Vec<(String, String)>> {
    let mut git = Command::new("git");
    // Windows: the text as it is in the commit, without a carriage return more.
    git.arg("-C").arg(here).args(["-c", "core.autocrlf=false", "archive", "--format=tar", commit, folder]);
    let answer = git.output().map_err(|e| format!("git: {e}"))?;
    if !answer.status.success() {
        return Err(format!("no folder and no commit with {folder}: {commit}\n{}", String::from_utf8_lossy(&answer.stderr)).into());
    }
    let mut files = Vec::new();
    let mut rest = &answer.stdout[..];
    // A tar archive: blocks of 512 bytes, one with name, size and kind before each file; an empty one ends it.
    while rest.len() >= 512 && rest[0] != 0 {
        let (head, after) = rest.split_at(512);
        let field = |from: usize, to: usize| {
            let bytes = &head[from..to];
            std::str::from_utf8(&bytes[..bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len())])
        };
        let size = usize::from_str_radix(field(124, 136)?.trim(), 8)?;
        let body = after.get(..size).ok_or("git archive: cut off")?;
        rest = after.get(size.next_multiple_of(512)..).unwrap_or_default();
        match head[156] {
            b'0' => {
                let (name, prefix) = (field(0, 100)?, field(345, 500)?);
                let path = if prefix.is_empty() { name.to_string() } else { format!("{prefix}/{name}") };
                let below = path.strip_prefix(folder).and_then(|p| p.strip_prefix('/')).ok_or_else(|| format!("git archive: {path}"))?;
                if let Some(stem) = below.strip_suffix(".luau") {
                    files.push((stem.to_string(), String::from_utf8(body.to_vec()).map_err(|e| format!("{path}: {e}"))?));
                }
            }
            // A name too long for the block comes in one of its own. We have none, and must not lose a file without a word.
            b'x' => return Err("git archive: a path of more than 255 characters".into()),
            _ => {}
        }
    }
    Ok(files)
}
