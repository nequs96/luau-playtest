//! Unit tests in Luau (`*.test.luau`, written for `zune test`): many in one process, each file in an engine of its own, each source text compiled
//! once for all of them.
mod command;
pub mod memory;
use crate::Settings;
pub use command::command;
use memory::Look;
use mlua::chunk::ChunkMode;
use mlua::{Function, Lua, LuaString, MultiValue, Table, Value, ffi};
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};

/// A text and the globals that the environment it runs in has of its own.
type Which = (u64, Vec<String>);

#[derive(Default)]
pub struct Cache {
    texts: Mutex<HashMap<u64, Arc<Vec<u8>>>>,
    codes: Mutex<HashMap<Which, Arc<Vec<u8>>>>,
}

impl Cache {
    fn compile(&self, source: &[u8]) -> mlua::Result<(u64, Arc<Vec<u8>>)> {
        let mut hasher = DefaultHasher::new();
        source.hash(&mut hasher);
        let key = hasher.finish();
        self.texts.lock().unwrap().entry(key).or_insert_with(|| Arc::new(source.to_vec()));
        Ok((key, self.code(&(key, Vec::new()))?))
    }

    fn text(&self, key: u64) -> String {
        self.texts.lock().unwrap().get(&key).map_or(String::new(), |text| String::from_utf8_lossy(text).into_owned())
    }

    /// The code of a text that `compile` has seen, for an environment with these globals of its own.
    ///
    /// Luau takes `math.floor` and the like as constants when it loads a module, and calls them the short way, only if its environment is marked as safe.
    /// That is right for what comes from the engine's own globals, which nobody can change. What the environment itself gives (`os`, `Vector3`, `print` ..) must
    /// be looked up there at every use: the compiler does so for every global that is written somewhere. So a line that writes them stands in front;
    /// it never runs, leaves no code behind, and no line number moves.
    fn code(&self, which: &Which) -> mlua::Result<Arc<Vec<u8>>> {
        if let Some(code) = self.codes.lock().unwrap().get(which) {
            return Ok(code.clone());
        }
        let text = self.texts.lock().unwrap().get(&which.0).cloned().ok_or_else(|| mlua::Error::runtime("not from zune.luau.compile"))?;
        let mut source = Vec::new();
        if !which.1.is_empty() {
            let writes: String = which.1.iter().map(|name| format!("{name} = nil ")).collect();
            source.extend_from_slice(format!("if false then {writes}end ").as_bytes());
        }
        source.extend_from_slice(&text);
        let code = Arc::new(crate::compiler().compile(&source)?);
        self.codes.lock().unwrap().insert(which.clone(), code.clone());
        Ok(code)
    }
}

/// The names that `env` has of its own, if everything else in it comes from the engine's globals; None = another kind of environment.
fn own_globals(lua: &Lua, env: &Table) -> mlua::Result<Option<Vec<String>>> {
    let below: Value = env.metatable().map_or(Ok(Value::Nil), |m| m.raw_get("__index"))?;
    if below != lua.globals().get::<Value>("_G")? {
        return Ok(None);
    }
    let mut own = Vec::new();
    for pair in env.pairs::<Value, Value>() {
        if let (Value::String(name), _) = pair? {
            own.push(name.to_string_lossy());
        }
    }
    own.sort();
    Ok(Some(own))
}

/// `function` once more with an environment of its own: the same code and machine code, new variables.
fn again(lua: &Lua, function: &Function, env: &Table) -> mlua::Result<Function> {
    // Safety: 1 is the function, 2 its new environment; only the new function stays.
    unsafe {
        lua.exec_raw((function, env), |state| {
            ffi::lua_clonefunction(state, 1);
            ffi::lua_insert(state, 1);
            ffi::lua_setfenv(state, 1);
            ffi::lua_settop(state, 1);
        })
    }
}

pub struct Report {
    pub passed: usize,
    pub failed: Vec<(String, String)>,
    pub megabytes: f64,
    pub look: Look,
}

struct Host {
    root: PathBuf,
    jit: bool,
    aliases: Vec<(String, PathBuf)>,
    cache: Arc<Cache>,
    loaded: Table,
    look: RefCell<Look>,
}

fn clean(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            part => out.push(part),
        }
    }
    out
}

impl Host {
    /// The file that `path`, asked for in the folder `from`, names.
    fn find(&self, from: &Path, path: &str) -> mlua::Result<PathBuf> {
        let base = match path.strip_prefix('@') {
            Some(rest) => {
                let (alias, below) = rest.split_once('/').unwrap_or((rest, ""));
                let folder = self.aliases.iter().find(|(name, _)| name == alias);
                folder.ok_or_else(|| mlua::Error::runtime(format!("no alias @{alias}")))?.1.join(below)
            }
            None => from.join(path),
        };
        let base = clean(&base);
        for ending in [".luau", ".lua"] {
            let file = PathBuf::from(format!("{}{ending}", base.display()));
            if file.is_file() {
                return Ok(file);
            }
            self.look.borrow_mut().file(&self.root, &file, None);
        }
        let file = base.join("init.luau");
        if file.is_file() { Ok(file) } else { Err(mlua::Error::runtime(format!("no module {path} from {}", from.display()))) }
    }
}

fn load_file(lua: &Lua, host: &Rc<Host>, file: &Path) -> mlua::Result<Function> {
    let source = std::fs::read(file).map_err(|e| mlua::Error::runtime(format!("{}: {e}", file.display())))?;
    host.look.borrow_mut().file(&host.root, file, Some(&source));
    let (_, code) = host.cache.compile(&source)?;
    let env = lua.create_table()?;
    let meta = lua.create_table()?;
    meta.raw_set("__index", lua.globals())?;
    env.set_metatable(Some(meta))?;
    let (inside, folder) = (host.clone(), file.parent().unwrap_or(Path::new("")).to_path_buf());
    let require = lua.create_function(move |lua, path: String| {
        let file = inside.find(&folder, &path)?;
        let name = file.to_string_lossy().into_owned();
        let known: Value = inside.loaded.raw_get(name.as_str())?;
        if !known.is_nil() {
            return Ok(known);
        }
        let value: Value = load_file(lua, &inside, &file)?.call(())?;
        inside.loaded.raw_set(name, &value)?;
        Ok(value)
    })?;
    env.raw_set("require", require)?;
    env.set_safeenv(true);
    let shown = file.strip_prefix(&host.root).unwrap_or(file);
    let function = lua.load(code.as_slice()).set_name(format!("@{}", shown.display())).set_mode(ChunkMode::Binary).set_environment(env).into_function()?;
    if host.jit {
        crate::settle_vectors(lua, &function, &String::from_utf8_lossy(&source))?;
    }
    Ok(function)
}

fn json_to_lua(lua: &Lua, value: &serde_json::Value) -> mlua::Result<Value> {
    use serde_json::Value as J;
    Ok(match value {
        J::Null => Value::Nil,
        J::Bool(b) => Value::Boolean(*b),
        J::Number(n) => Value::Number(n.as_f64().unwrap_or(f64::NAN)),
        J::String(s) => Value::String(lua.create_string(s)?),
        J::Array(list) => {
            let out = lua.create_table_with_capacity(list.len(), 0)?;
            for (i, v) in list.iter().enumerate() {
                out.raw_set(i + 1, json_to_lua(lua, v)?)?;
            }
            Value::Table(out)
        }
        J::Object(map) => {
            let out = lua.create_table_with_capacity(0, map.len())?;
            for (k, v) in map {
                out.raw_set(k.as_str(), json_to_lua(lua, v)?)?;
            }
            Value::Table(out)
        }
    })
}

/// The part of `zune` the suites use.
fn zune(lua: &Lua, host: &Rc<Host>, testing: Table) -> mlua::Result<Table> {
    let at = {
        let root = host.root.clone();
        move |path: String| root.join(path)
    };
    let failed = |path: &Path, e: std::io::Error| mlua::Error::runtime(format!("{}: {e}", path.display()));
    let fs = lua.create_table()?;
    let (to, from) = (at.clone(), host.clone());
    fs.raw_set(
        "readFile",
        lua.create_function(move |lua, path: String| {
            let path = to(path);
            let data = std::fs::read(&path);
            from.look.borrow_mut().file(&from.root, &path, data.as_deref().ok());
            lua.create_string(data.map_err(|e| failed(&path, e))?)
        })?,
    )?;
    let (to, from) = (at.clone(), host.clone());
    fs.raw_set(
        "writeFile",
        lua.create_function(move |_, (path, data): (String, LuaString)| {
            from.look.borrow_mut().not_kept = Some(format!("writes {path}"));
            let path = to(path);
            std::fs::write(&path, data.as_bytes()).map_err(|e| failed(&path, e))
        })?,
    )?;
    let (to, from) = (at.clone(), host.clone());
    fs.raw_set(
        "entries",
        lua.create_function(move |lua, path: String| {
            let path = to(path);
            from.look.borrow_mut().folder(&from.root, &path);
            let out = lua.create_table()?;
            for entry in std::fs::read_dir(&path).map_err(|e| failed(&path, e))? {
                let entry = entry.map_err(|e| failed(&path, e))?;
                let row = lua.create_table()?;
                row.raw_set("name", entry.file_name().to_string_lossy().into_owned())?;
                row.raw_set("kind", if entry.file_type().is_ok_and(|t| t.is_dir()) { "directory" } else { "file" })?;
                out.raw_push(row)?;
            }
            Ok(out)
        })?,
    )?;
    let (to, from) = (at.clone(), host.clone());
    fs.raw_set(
        "stat",
        lua.create_function(move |lua, path: String| {
            let out = lua.create_table()?;
            let path = to(path);
            let kind = std::fs::metadata(&path).map(|m| if m.is_dir() { "directory" } else { "file" });
            match kind {
                Ok("directory") => from.look.borrow_mut().folder(&from.root, &path),
                _ => from.look.borrow_mut().file(&from.root, &path, std::fs::read(&path).as_deref().ok()),
            }
            out.raw_set("kind", kind.unwrap_or("none"))?;
            Ok(out)
        })?,
    )?;

    let json = lua.create_table()?;
    json.raw_set("decode", lua.create_function(|lua, text: LuaString| json_to_lua(lua, &serde_json::from_slice(&text.as_bytes()).map_err(mlua::Error::external)?))?)?;
    let serde = lua.create_table()?;
    serde.raw_set("json", json)?;

    // `compile` hands out the key of the shared code, not the code: `load` is all the suites do with it.
    let luau = lua.create_table()?;
    let cache = host.cache.clone();
    luau.raw_set("compile", lua.create_function(move |lua, source: LuaString| lua.create_string(cache.compile(&source.as_bytes())?.0.to_le_bytes()))?)?;
    let (cache, jit, made) = (host.cache.clone(), host.jit, RefCell::new(HashMap::<(Which, String), Function>::new()));
    luau.raw_set(
        "load",
        lua.create_function(move |lua, (key, options): (LuaString, Option<Table>)| {
            let key: [u8; 8] = key.as_bytes().as_ref().try_into().map_err(|_| mlua::Error::runtime("not from zune.luau.compile"))?;
            let (mut name, mut env) = (None, None);
            if let Some(options) = options {
                name = options.get::<Option<String>>("chunk_name")?;
                env = options.get::<Option<Table>>("env")?;
            }
            let name = name.unwrap_or("load".into());
            let key = u64::from_le_bytes(key);
            let load = |code: &[u8], env: Option<Table>| {
                let chunk = lua.load(code).set_name(format!("@{name}")).set_mode(ChunkMode::Binary);
                let function = if let Some(env) = env { chunk.set_environment(env) } else { chunk }.into_function()?;
                if jit {
                    crate::settle_vectors(lua, &function, &cache.text(key))?;
                }
                Ok(function)
            };
            let Some((env, own)) = env.as_ref().map(|env| own_globals(lua, env)).transpose()?.flatten().and_then(|own| Some((env.clone()?, own))) else {
                return load(&cache.code(&(key, Vec::new()))?, env);
            };
            env.set_safeenv(true);
            // A suite makes the game's modules anew for nearly every test. Nothing in their code belongs to one environment, so it is loaded once.
            let which = ((key, own), name.clone());
            let known = made.borrow().get(&which).cloned();
            let function = match known {
                Some(function) => function,
                None => {
                    let function = load(&cache.code(&which.0)?, Some(env.clone()))?;
                    made.borrow_mut().insert(which, function.clone());
                    function
                }
            };
            again(lua, &function, &env)
        })?,
    )?;

    let process = lua.create_table()?;
    // Empty, so that each question for a variable is seen.
    let (env, meta, from) = (lua.create_table()?, lua.create_table()?, host.clone());
    meta.raw_set(
        "__index",
        lua.create_function(move |_, (_, name): (Table, String)| {
            let value = std::env::var(&name).ok();
            from.look.borrow_mut().env(&name, value.as_deref());
            Ok(value)
        })?,
    )?;
    env.set_metatable(Some(meta))?;
    process.raw_set("env", env)?;
    process.raw_set("args", lua.create_table()?)?;
    let from = host.clone();
    process.raw_set(
        "run",
        lua.create_function(move |lua, (program, args): (String, Option<Vec<String>>)| {
            from.look.borrow_mut().not_kept = Some(format!("starts {program}"));
            let done = std::process::Command::new(&program).args(args.unwrap_or_default()).current_dir(&from.root).output();
            let done = done.map_err(|e| mlua::Error::runtime(format!("{program}: {e}")))?;
            let out = lua.create_table()?;
            out.raw_set("ok", done.status.success())?;
            out.raw_set("code", done.status.code())?;
            out.raw_set("stdout", lua.create_string(&done.stdout)?)?;
            out.raw_set("stderr", lua.create_string(&done.stderr)?)?;
            Ok(out)
        })?,
    )?;

    let zune = lua.create_table()?;
    for (name, part) in [("testing", testing), ("fs", fs), ("serde", serde), ("luau", luau), ("process", process)] {
        zune.raw_set(name, part)?;
    }
    Ok(zune)
}

/// Runs one suite. An error while the file itself loads counts as one failure.
pub fn run(settings: &Settings, suite: &Path, cache: &Arc<Cache>, jit: bool, only: Option<&str>) -> mlua::Result<Report> {
    let root = &settings.root;
    let lua = Lua::new();
    lua.set_compiler(crate::compiler());
    lua.enable_jit(false);
    if jit {
        crate::hot_functions(&lua);
    }
    let host = Rc::new(Host {
        root: root.clone(),
        jit,
        aliases: settings.modules.iter().map(|(alias, folder)| (alias.clone(), root.join(folder))).collect(),
        cache: cache.clone(),
        loaded: lua.create_table()?,
        look: RefCell::default(),
    });
    let report = Rc::new(RefCell::new(Report { passed: 0, failed: Vec::new(), megabytes: 0.0, look: Look::default() }));
    let into = report.clone();
    let done = lua.create_function(move |_, (name, ok, error): (String, bool, LuaString)| {
        let mut report = into.borrow_mut();
        if ok {
            report.passed += 1;
        } else {
            report.failed.push((name, error.to_string_lossy()));
        }
        Ok(())
    })?;
    let testing: Table = lua.load(include_str!("../luau/expect.luau")).set_name("=expect").call((done, only))?;
    lua.globals().set("zune", zune(&lua, &host, testing)?)?;
    if settings.test_roblox {
        lua.load(include_str!("../luau/roblox.luau")).set_name("=roblox").call::<Function>((lua.globals(), lua.create_table()?, lua.create_table()?))?;
    }
    let from = host.clone();
    let note = lua.create_function(move |_, what: String| {
        from.look.borrow_mut().not_kept.get_or_insert(what);
        Ok(())
    })?;
    let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |t| t.subsec_nanos());
    let finish: Function = lua.load(include_str!("../luau/watch.luau")).set_name("=watch").call((note, seed))?;
    // Each file gets a `require` of its own; the engine's would be taken first, as a fast import.
    lua.globals().raw_set("require", Value::Nil)?;
    lua.sandbox(true)?;

    if let Err(e) = load_file(&lua, &host, suite).and_then(|f| f.call::<MultiValue>(())) {
        report.borrow_mut().failed.push(("the file itself".into(), e.to_string()));
    }
    finish.call::<()>(())?;
    let megabytes = lua.used_memory() as f64 / 1048576.0;
    let mut out = report.borrow_mut();
    Ok(Report { passed: out.passed, failed: std::mem::take(&mut out.failed), megabytes, look: host.look.take() })
}
