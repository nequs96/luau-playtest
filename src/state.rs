//! One Luau engine with the modules of `Sources` in it. Not shared between threads: every thread makes its own.
use crate::{Sources, compiler, resolve};
use mlua::chunk::ChunkMode;
use mlua::state::{GcIncParams, GcMode};
use mlua::{Function, Lua, Table, Value, Variadic, VmState, ffi};
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io::Write;
use std::rc::Rc;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Duration;

pub type Out = Rc<RefCell<dyn Write>>;
type Hook = Box<dyn FnOnce(&Sim, &Value) -> mlua::Result<()>>;

/// A handle: a clone is the same engine.
#[derive(Clone)]
pub struct Sim {
    pub lua: Lua,
    inner: Rc<Inner>,
}

struct Inner {
    sources: Arc<Sources>,
    loaded: Table,
    /// `node(name)` = the stand-in for `script` in a module, see luau/roblox.luau.
    node: Function,
    hooks: RefCell<HashMap<String, Vec<Hook>>>,
    watch: Cell<Option<JoinHandle<()>>>,
}

impl Sim {
    /// `print` of the scripts goes to `out`.
    pub fn new(sources: Arc<Sources>, out: Out) -> mlua::Result<Sim> {
        let lua = Lua::new();
        lua.set_compiler(compiler());
        // The heap may grow to 1.5 times of what lives (usual: twice): a tenth less memory, no measurable time.
        lua.gc_set_mode(GcMode::Incremental(GcIncParams::default().goal(150)));
        let tostring: Function = lua.globals().get("tostring")?;
        let print = lua.create_function(move |_, args: Variadic<Value>| {
            let mut line = Vec::new();
            for (i, value) in args.iter().enumerate() {
                if i > 0 {
                    line.push(b'\t');
                }
                line.extend_from_slice(&tostring.call::<mlua::LuaString>(value)?.as_bytes());
            }
            line.push(b'\n');
            out.borrow_mut().write_all(&line).map_err(mlua::Error::external)
        })?;
        lua.globals().set("print", print)?;
        // Each module gets a `require` of its own; the engine's would be taken first, as a fast import.
        lua.globals().raw_set("require", Value::Nil)?;
        let loaded = lua.create_table()?;
        let tree = lua.create_table()?;
        for (place, alias) in &sources.tree {
            tree.raw_set(place.as_str(), alias.as_str())?;
        }
        let names = lua.create_table()?;
        for name in sources.modules.keys() {
            names.raw_set(name.as_str(), true)?;
        }
        let node: Function = lua.load(include_str!("luau/roblox.luau")).set_name("=roblox").call((lua.globals(), tree, names))?;
        // As the `luau` program does: without it the engine may not use its fast built-ins (`math.floor` and so on).
        lua.sandbox(true)?;
        let watch = Cell::new(Some(hot_functions(&lua)));
        Ok(Sim { lua, inner: Rc::new(Inner { sources, loaded, node, hooks: RefCell::default(), watch }) })
    }

    /// Ends the thread of `hot_functions` and waits for that (some milliseconds): a process that forks must have no other thread. The functions that
    /// have machine code keep it; `hot_functions(&sim.lua)` starts anew, in the child as well.
    pub fn before_fork(&self) {
        self.lua.remove_interrupt();
        if let Some(watch) = self.inner.watch.take() {
            let _ = watch.join();
        }
    }

    pub fn require(&self, name: &str) -> mlua::Result<Value> {
        let known: Value = self.inner.loaded.raw_get(name)?;
        if !known.is_nil() {
            return Ok(known);
        }
        let value: Value = self.load(name)?.call(())?;
        self.inner.loaded.raw_set(name, &value)?;
        let hooks = self.inner.hooks.borrow_mut().remove(name).unwrap_or_default();
        for hook in hooks {
            hook(self, &value)?;
        }
        Ok(value)
    }

    /// Runs `f` with the value of module `name` when that has just been loaded, before whoever asked for it gets it; at once if it is there.
    /// So native functions get into a module without loading it earlier than the script would, or at all when no script asks for it.
    pub fn on_load(&self, name: &str, f: impl FnOnce(&Sim, &Value) -> mlua::Result<()> + 'static) -> mlua::Result<()> {
        let known: Value = self.inner.loaded.raw_get(name)?;
        if !known.is_nil() {
            return f(self, &known);
        }
        self.inner.hooks.borrow_mut().entry(name.into()).or_default().push(Box::new(f));
        Ok(())
    }

    /// Puts `value` in the place of module `name` for whoever requires it from now on (native Rust in the place of a hot module).
    pub fn replace(&self, name: &str, value: Value) -> mlua::Result<()> {
        self.inner.loaded.raw_set(name, value)
    }

    /// Runs the module `name` as a program with `args` as its `...`.
    pub fn script(&self, name: &str, args: &[String]) -> mlua::Result<()> {
        self.load(name)?.call::<()>(Variadic::from_iter(args.iter().cloned()))
    }

    /// The module as a function not yet called, with a `require` of its own that knows where it stands.
    fn load(&self, name: &str) -> mlua::Result<Function> {
        let lua = &self.lua;
        let module = self.inner.sources.modules.get(name).ok_or_else(|| mlua::Error::runtime(format!("no module {name}")))?;
        let env = lua.create_table()?;
        let meta = lua.create_table()?;
        meta.raw_set("__index", lua.globals())?;
        env.set_metatable(Some(meta))?;
        // Without `self`: an engine that is held by its own function would never be freed.
        let (from, inner) = (name.to_string(), self.inner.clone());
        let require = move |lua: &Lua, what: Value| {
            let name = match &what {
                Value::String(path) => resolve(&from, &path.to_string_lossy()),
                // `require(script.Parent.Prices)`: the stand-in knows its module.
                Value::Table(node) => {
                    node.raw_get::<Option<String>>("__module")?.ok_or_else(|| mlua::Error::runtime(format!("{from}: require of something that is no module")))?
                }
                _ => return Err(mlua::Error::runtime(format!("{from}: require of a {}", what.type_name()))),
            };
            Sim { lua: lua.clone(), inner: inner.clone() }.require(&name)
        };
        env.raw_set("require", lua.create_function(require)?)?;
        if module.source.contains("script") {
            env.raw_set("script", self.inner.node.call::<Value>(name)?)?;
        }
        env.set_safeenv(true);
        let chunk = match module.bytecode() {
            Some(code) => lua.load(code).set_mode(ChunkMode::Binary),
            None => lua.load(module.source.as_bytes()),
        };
        let function = chunk.set_name(format!("={name}")).set_environment(env).into_function()?;
        settle(lua, &function, &module.source)?;
        Ok(function)
    }
}

/// Luau's machine code rounds `a % b` (of fractions, or beyond 2^53) and `vector.dot`, `cross`, `magnitude`, `normalize` otherwise than its interpreter does. A
/// module with one of them therefore gets machine code as a whole before it first runs: else its numbers would depend on when `hot_functions` came by. All other
/// arithmetic is the same either way.
pub fn settle(lua: &Lua, module: &Function, source: &str) -> mlua::Result<()> {
    if source.contains("vector.") || has_modulo(source) {
        // Safety: the function is the only thing on the stack, and the call leaves it there.
        unsafe { lua.exec_raw::<()>(module, |state| ffi::luau_codegen_compile(state, -1))? };
    }
    Ok(())
}

/// Whether a `%` stands between two values. One in a text ("10%d") may count as well: that costs a little time and nothing else.
fn has_modulo(source: &str) -> bool {
    let bytes = source.as_bytes();
    let value = |b: &u8| b.is_ascii_alphanumeric() || b"_)]}(#-.=".contains(b);
    let near = |mut side: Box<dyn Iterator<Item = &u8> + '_>| side.find(|b| !b.is_ascii_whitespace()).is_some_and(value);
    (0..bytes.len()).any(|i| bytes[i] == b'%' && near(Box::new(bytes[..i].iter().rev())) && near(Box::new(bytes[i + 1..].iter())))
}

/// Machine code only for the functions that are seen running twice: to make it for all modules takes as long as three runs save with it, and no list
/// of names has to follow the game. Every few milliseconds a thread asks the engine to look what it is doing; in between that costs nothing.
/// When a function gets its machine code depends on the clock, what it computes does not. A profiler's `set_interrupt` takes the place of this.
pub fn hot_functions(lua: &Lua) -> JoinHandle<()> {
    lua.enable_jit(false);
    let seen = RefCell::new(HashMap::new());
    let look = lua.set_interrupt_oneshot(move |lua| {
        let running = lua.inspect_stack(0, |frame| {
            let source = frame.source();
            // The main part of a module runs once, and its machine code would be that of all its functions.
            (source.what == "Lua").then(|| ((source.source.map(Cow::into_owned), source.line_defined), frame.function()))
        });
        if let Some(Some((name, function))) = running {
            let mut seen = seen.borrow_mut();
            let times = seen.entry(name).or_insert(0);
            *times += 1;
            if *times == 2 {
                // Safety: the function is the only thing on the stack, and the call leaves it there.
                unsafe { lua.exec_raw::<()>(function, |state| ffi::luau_codegen_compile(state, -1))? };
            }
        }
        Ok(VmState::Continue)
    });
    // Ends with the engine: then nobody can be asked any more.
    std::thread::spawn(move || {
        while look.arm() {
            std::thread::sleep(Duration::from_millis(3));
        }
    })
}
