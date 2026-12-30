# luau-playtest
Using the program on a game: read `skills/playtest/SKILL.md`.
Working on the program itself:
- One crate. `sources.rs` modules of a game, `state.rs` one engine, `rounding.rs` which modules need machine code from the start, `runs.rs` many runs over threads,
  `stats.rs` what they say, `suites/` unit tests, `check.rs` golden outputs, `main.rs` the commands, `luau/` what runs inside the engine.
- Build only from inside this folder (`.cargo/config.toml`). `cargo test --release`; then in `examples/tower-defense`: `playtest test`, `playtest check`.
- Output must be the same for every number of threads and on every system: no order of a hash table, no clock, no unseeded chance in anything that is printed.
- Everything has to work on Windows: std paths, no shell.
- Short and plain. A comment says why, not what.
