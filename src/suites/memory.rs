//! What each suite looked at and what came out of it. The same program on the same files gives the same result, so `playtest test --changed` runs only the suites
//! whose files, folders or variables are not as they were. A suite with chance or time in it, or one that starts another program, is never remembered.
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// How many results of a suite stay: going back to an older version of a file costs nothing either.
const KEPT: usize = 4;

pub fn hash(data: &[u8]) -> String {
    let mut hasher = DefaultHasher::new();
    data.hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// The names in a folder; what is in the files is another matter.
fn folder(path: &Path) -> Value {
    let Ok(entries) = std::fs::read_dir(path) else { return Value::Null };
    let mut names: Vec<String> = entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    json!(hash(names.join("/").as_bytes()))
}

/// The path below the root, with `/` on every system.
fn short(root: &Path, path: &Path) -> String {
    path.strip_prefix(root).unwrap_or(path).to_string_lossy().replace('\\', "/")
}

/// Everything one run of a suite looked at. Files that were looked for and are not there count as well: one that appears later changes the result.
#[derive(Default)]
pub struct Look {
    files: Map<String, Value>,
    folders: Map<String, Value>,
    env: Map<String, Value>,
    /// Why its result says nothing about the next run.
    pub not_kept: Option<String>,
}

impl Look {
    pub fn file(&mut self, root: &Path, path: &Path, data: Option<&[u8]>) {
        let name = short(root, path);
        let now = data.map_or(Value::Null, |d| json!(hash(d)));
        if self.files.get(&name).is_some_and(|before| *before != now) {
            self.not_kept = Some(format!("{name} changed meanwhile"));
        }
        self.files.insert(name, now);
    }
    pub fn folder(&mut self, root: &Path, path: &Path) {
        self.folders.insert(short(root, path), folder(path));
    }
    pub fn env(&mut self, name: &str, value: Option<&str>) {
        self.env.insert(name.into(), json!(value));
    }
}

pub struct Memory {
    file: PathBuf,
    program: String,
    rows: Mutex<HashMap<String, Vec<Value>>>,
    /// Hashes of today's files, each made once.
    today: Mutex<HashMap<String, Value>>,
}

impl Memory {
    pub fn open(root: &Path) -> Memory {
        let file = std::env::var_os("PLAYTEST_MEMORY").map_or_else(|| root.join(".playtest").join("suites.jsonl"), PathBuf::from);
        let mut rows: HashMap<String, Vec<Value>> = HashMap::new();
        // Another build of this program may judge otherwise.
        let program = std::env::current_exe().and_then(std::fs::read).map_or(String::new(), |data| hash(&data));
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        for line in text.lines() {
            // Half a line from a run that was stopped is no result.
            if let Ok(row) = serde_json::from_str::<Value>(line)
                && row["program"] == program.as_str()
            {
                let list = rows.entry(row["suite"].as_str().unwrap_or_default().into()).or_default();
                list.push(row);
                if list.len() > KEPT {
                    list.remove(0);
                }
            }
        }
        if let Some(folder) = file.parent().filter(|folder| !folder.exists()) {
            // Nothing for the game's repository.
            let _ = std::fs::create_dir_all(folder).and_then(|()| std::fs::write(folder.join(".gitignore"), "*\n"));
        }
        // Several runs share the file and only add to it. When it has grown large, what nobody needs any more goes.
        if text.len() > 50_000_000 {
            let new = file.with_extension(format!("{}.new", std::process::id()));
            let kept: String = rows.values().flatten().map(|row| format!("{row}\n")).collect();
            let _ = std::fs::write(&new, kept).and_then(|()| std::fs::rename(&new, &file));
        }
        Memory { file, program, rows: Mutex::new(rows), today: Mutex::default() }
    }

    fn is_today(&self, root: &Path, row: &Value) -> bool {
        if !row["not_kept"].is_null() {
            return false;
        }
        let each = |kind: &str, now: &dyn Fn(&str) -> Value| row[kind].as_object().is_some_and(|all| all.iter().all(|(name, was)| now(name) == *was));
        let cached = |name: &str, make: &dyn Fn() -> Value| self.today.lock().unwrap().entry(name.into()).or_insert_with(make).clone();
        each("files", &|name| cached(name, &|| std::fs::read(root.join(name)).map_or(Value::Null, |d| json!(hash(&d)))))
            && each("folders", &|name| cached(&format!("{name}/"), &|| folder(&root.join(name))))
            && each("env", &|name| json!(std::env::var(name).ok()))
    }

    /// The result of this suite, if everything it looked at is as it was.
    pub fn find(&self, root: &Path, suite: &str) -> Option<Value> {
        let rows = self.rows.lock().unwrap().get(suite).cloned().unwrap_or_default();
        rows.into_iter().rev().find(|row| self.is_today(root, row))
    }

    /// The suites that read this file the last time, or have never run.
    pub fn reads(&self, suite: &str, file: &str) -> bool {
        self.rows.lock().unwrap().get(suite).and_then(|rows| rows.last()).is_none_or(|row| row["files"].get(file).is_some())
    }

    /// Seconds of its last run; a suite that nobody knows counts as long.
    pub fn seconds(&self, suite: &str) -> f64 {
        self.rows.lock().unwrap().get(suite).and_then(|rows| rows.last()?["result"]["seconds"].as_f64()).unwrap_or(f64::MAX)
    }

    pub fn keep(&self, suite: &str, look: Look, result: Value) {
        let row = json!({ "suite": suite, "program": self.program, "not_kept": look.not_kept, "files": look.files, "folders": look.folders, "env": look.env, "result": result });
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&self.file) {
            // One write, so that the lines of two runs do not mix.
            let _ = file.write_all(format!("{row}\n").as_bytes());
        }
        self.rows.lock().unwrap().entry(suite.into()).or_default().push(row);
    }
}
