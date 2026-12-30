//! The modules of a game by name ("shared/Prices"), read from its files or from a git commit, compiled once and shared by all threads.
use crate::{Result, Settings, commit, rounding};
use mlua::chunk::Compiler;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, OnceLock};

/// One module: its text as the engine gets it, compiled when the first of the threads asks for it.
pub struct Module {
    pub source: String,
    bytecode: OnceLock<Option<Vec<u8>>>,
    rounds: OnceLock<bool>,
}

impl Module {
    /// None when the text does not compile: loading the text itself then gives the error, and only to a run that needs this module.
    pub fn bytecode(&self) -> Option<&[u8]> {
        self.bytecode.get_or_init(|| compiler().compile(&self.source).ok()).as_deref()
    }

    /// Whether it needs machine code from the start, see `settle`.
    pub fn rounds(&self) -> bool {
        *self.rounds.get_or_init(|| rounding::differs(&self.source))
    }
}

#[derive(Clone, Default)]
pub struct Sources {
    pub modules: HashMap<String, Arc<Module>>,
    /// Place in Roblox's tree -> alias, see `Settings::tree`.
    pub tree: Vec<(String, String)>,
}

pub fn compiler() -> Compiler {
    Compiler::new().set_optimization_level(2)
}

/// Every `.luau` and `.lua` below `dir`, as (path below `dir` with `/` and without the ending, text); without `deep` only those in `dir` itself.
pub fn read_all(dir: &Path, deep: bool) -> Result<Vec<(String, String)>> {
    fn walk(dir: &Path, below: &str, deep: bool, out: &mut Vec<(String, String)>) -> Result<()> {
        let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for entry in entries {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.file_type()?.is_dir() {
                if deep {
                    walk(&entry.path(), &format!("{below}{name}/"), deep, out)?;
                }
            } else if let Some(stem) = name.strip_suffix(".luau").or_else(|| name.strip_suffix(".lua")) {
                let text = std::fs::read_to_string(entry.path()).map_err(|e| format!("{}: {e}", entry.path().display()))?;
                out.push((format!("{below}{stem}"), text));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(dir, "", deep, &mut out)?;
    Ok(out)
}

impl Sources {
    /// The game that `settings` describe: its files on disk, or as they were in the git commit `at`.
    pub fn load(settings: &Settings, at: Option<&str>) -> Result<Sources> {
        let mut sources = Sources { modules: HashMap::new(), tree: settings.tree.clone() };
        for (alias, folder) in &settings.modules {
            let files = match at {
                Some(commit) => commit::read(&settings.root, commit, folder)?,
                None => read_all(&settings.root.join(folder), true)?,
            };
            for (name, text) in files {
                sources.add(&format!("{alias}/{name}"), text);
            }
        }
        Ok(sources)
    }

    /// Puts a module in, in the place of one with the same name. A folder's `init` is known by the name of the folder.
    pub fn add(&mut self, name: &str, source: String) {
        let name = name.strip_suffix("/init").unwrap_or(name);
        self.modules.insert(name.into(), Arc::new(Module { source, bytecode: OnceLock::new(), rounds: OnceLock::new() }));
    }

    /// Changes one number of a module that returns a table: `shared/TowerConfig.archer.price=120`. The value is a Luau expression in which `old` is the value
    /// of before (`old * 1.2`). An index of a list is a number: `shared/WaveConfig.3.count=20`.
    pub fn set(&mut self, change: &str) -> Result<()> {
        let bad = || format!("--set {change}: expected <module>.<field>[.<field>..]=<value>, for example shared/TowerConfig.archer.price=120");
        let (path, value) = change.split_once('=').ok_or_else(bad)?;
        let (module, fields) = path.trim().trim_start_matches('@').split_once('.').ok_or_else(bad)?;
        let text = self.modules.get(module).ok_or_else(|| format!("--set {change}: no module {module}"))?.source.clone();
        let keys: Vec<String> = fields.split('.').map(|f| if f.parse::<u64>().is_ok() { f.to_string() } else { format!("{f:?}") }).collect();
        let mut hidden = format!("{module}__");
        while self.modules.contains_key(&hidden) {
            hidden.push('_');
        }
        self.add(&hidden, text);
        let wrapper = include_str!("luau/set.luau");
        let short = hidden.rsplit('/').next().unwrap_or(&hidden);
        let text = wrapper
            .replace("MODULE", &format!("{:?}", format!("./{short}")))
            .replace("KEYS", &keys.join(", "))
            .replace("VALUE", value)
            .replace("CHANGE", &format!("{change:?}"));
        self.add(module, text);
        Ok(())
    }
}

/// The module that `path`, asked for by module `from`, names: "@shared/a/b", "./b", "../b", "@self/b" -> "shared/a/b".
pub fn resolve(from: &str, path: &str) -> String {
    let mut parts: Vec<&str> = from.split('/').collect();
    let below = match path.strip_prefix("@self") {
        Some(below) if below.is_empty() || below.starts_with('/') => below,
        _ => match path.strip_prefix('@') {
            Some(name) => return name.to_string(),
            None => {
                parts.pop();
                path
            }
        },
    };
    for part in below.split('/') {
        match part {
            "." | "" => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    parts.join("/")
}
