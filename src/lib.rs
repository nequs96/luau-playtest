//! Headless playtests for Luau games. A game's own modules are loaded from its files into an embedded Luau engine; a simulated player written in Luau
//! plays whole runs on them, many side by side.
pub mod check;
mod commit;
mod rounding;
pub mod runs;
pub mod settings;
pub mod sources;
pub mod state;
pub mod stats;
pub mod suites;

pub use commit::read as read_commit;
pub use settings::Settings;
pub use sources::{Sources, compiler, resolve};
pub use state::{Sim, hot_functions, settle};

pub type Result<T, E = Box<dyn std::error::Error + Send + Sync>> = std::result::Result<T, E>;
