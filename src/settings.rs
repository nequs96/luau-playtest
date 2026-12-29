//! `playtest.toml` in the folder of a game.
use crate::Result;
use std::path::{Path, PathBuf};

pub const FILE: &str = "playtest.toml";

#[derive(Clone, Debug)]
pub struct Settings {
    pub root: PathBuf,
    /// Alias -> folder below the root: `shared = "src/shared"` makes `src/shared/Prices.luau` the module `shared/Prices`, asked for as `require("@shared/Prices")`.
    pub modules: Vec<(String, String)>,
    /// Place in Roblox's tree -> alias: `"ReplicatedStorage.Shared" = "shared"`, for games that `require(ReplicatedStorage.Shared.Prices)`.
    pub tree: Vec<(String, String)>,
    /// One engine for all runs of a thread. Faster, but only right when no module of the game keeps something from one run to the next.
    pub reuse: bool,
    /// Folders with `*.test.luau`.
    pub tests: Vec<String>,
    /// Whether tests see the stand-ins for Roblox (`Vector3`, `game` ..); off for suites that bring their own.
    pub test_roblox: bool,
    /// Name -> command whose output `playtest check` compares with `golden/<name>.txt`.
    pub checks: Vec<(String, String)>,
}

impl Settings {
    /// The nearest `playtest.toml` from `start` upwards.
    pub fn find(start: &Path) -> Result<Settings> {
        let start = std::path::absolute(start)?;
        let root = start.ancestors().find(|dir| dir.join(FILE).is_file());
        Settings::read(root.ok_or_else(|| format!("no {FILE} in {} or above it", start.display()))?)
    }

    pub fn read(root: &Path) -> Result<Settings> {
        let file = root.join(FILE);
        let text = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let table: toml::Table = text.parse().map_err(|e| format!("{}: {e}", file.display()))?;
        for key in table.keys() {
            if !["modules", "tree", "run", "test", "check"].contains(&key.as_str()) {
                return Err(format!("{}: unknown section [{key}]", file.display()).into());
            }
        }
        let pairs = |section: &str| -> Result<Vec<(String, String)>> {
            let Some(section_table) = table.get(section) else { return Ok(Vec::new()) };
            let rows = section_table.as_table().ok_or_else(|| format!("{FILE}: [{section}] is no section"))?;
            rows.iter().map(|(k, v)| Ok((k.clone(), v.as_str().ok_or_else(|| format!("{FILE}: {section}.{k} is no text"))?.to_string()))).collect()
        };
        let tests = table.get("test").and_then(|t| t.get("folders")).and_then(|f| f.as_array());
        let settings = Settings {
            root: root.to_path_buf(),
            modules: pairs("modules")?,
            tree: pairs("tree")?,
            reuse: table.get("run").and_then(|r| r.get("reuse")).and_then(|r| r.as_bool()).unwrap_or(false),
            tests: tests.map_or(vec!["tests".into()], |list| list.iter().filter_map(|v| v.as_str().map(String::from)).collect()),
            test_roblox: table.get("test").and_then(|t| t.get("roblox")).and_then(|r| r.as_bool()).unwrap_or(true),
            checks: pairs("check")?,
        };
        if settings.modules.is_empty() {
            return Err(format!("{}: [modules] is empty: say where the game's modules are", file.display()).into());
        }
        Ok(settings)
    }
}
