# luau-playtest

**Play your Luau game hundreds of times without the game.** `playtest` loads your game's own modules (prices, rules, waves, drops) straight from their files into an
embedded Luau engine, lets a simulated player play whole runs on them, and tells you how long a run takes, where players get stuck, and whether your last change really
did anything. No Roblox Studio, no copy of your rules, no waiting.

```
$ playtest run sim/player --who beginner --seeds 1-200
beginner, 200 runs
                              lowest       p10    median       p90   highest    runs
  won                              0         0         1         1         1     200
  wave                             3         3        10        10        10     200
  minutes                       2.23      2.42      9.98      10.8      11.6     200
  lives                            0         0        11        20        20     200
  towers                           2         2        10        10        10     200
  cash_left                      142       156      1107      1217      1287     200
```

```
$ playtest compare sim/player --who average --seeds 1-64 --set shared/TowerConfig.cannon.price=old*0.7
average, 64 runs
  mean                        before     after    change        +-  
  won                           0.91         1      0.09      0.07  clear
  wave                            10        10         0         0  no change
  minutes                       8.48      8.41     -0.06      0.06  not clear: a change of this size needs about 66 seeds
  lives                         17.4      19.7      2.28      1.48  clear
  towers                          10        10         0         0  no change
  cash_left                   1058.7    1138.7      80.0      34.4  clear
```

Good for tower defense, tycoons, simulators, idle games, roguelikes, boss fights: whatever is decided by numbers. Not for whatever is decided by physics, looks or feel.

## What it does
- **Your real rules.** Modules are read from your project, or from any git commit (`--at HEAD~3`). Nothing is copied, so nothing can drift apart.
- **Try numbers without editing files.** `--set shared/WaveConfig.3.1.2=old*1.5`
- **Paired comparisons.** The same seeds before and after a change, run by run. You see the change, how sure it is, and how many seeds a change of that size needs.
- **Many cores.** Same output whatever the number of threads.
- **Unit tests.** Runs `*.test.luau` written for [zune](https://github.com/Scythe-Technology/zune) (`zune.testing.test`, `expect`), many files in one process; `--changed` runs
  only the files that read something that changed.
- **Golden outputs.** `playtest check` tells when a change moved a result that you did not mean to move.
- **Made for Claude, too.** [`skills/playtest/SKILL.md`](skills/playtest/SKILL.md) teaches an AI agent to set it up, write the simulated player and read the results.

## Install
You need [Rust](https://rustup.rs) and a C++ compiler: on macOS `xcode-select --install`, on Windows the *Visual Studio Build Tools* with "Desktop development with C++", on
Linux `g++` or `clang`. Luau itself is built along, there is nothing else to install.

```sh
git clone https://github.com/nequs96/luau-playtest
cd luau-playtest
cargo install --path . --locked
```
Build from inside the folder: its `.cargo/config.toml` switches off Luau's internal checks, which makes everything a tenth faster.

## Try it
```sh
cd examples/tower-defense
playtest run sim/player --seeds 1-100
playtest compare sim/player --seeds 1-100 --set shared/GameConfig.start_cash=350
playtest test
playtest check
```

## Your own game
1. `playtest init` in the folder of the game writes `playtest.toml` and `playtest/player.luau`.
2. Say in `playtest.toml` where your modules are:
   ```toml
   [modules]
   shared = "src/shared"      # src/shared/Prices.luau = require("@shared/Prices")
   sim = "playtest"

   [tree]                     # only if your game requires by instance
   "ReplicatedStorage.Shared" = "shared"
   ```
   `require("@shared/Prices")`, `require("./Prices")`, `require(script.Parent.Prices)` and `require(game:GetService("ReplicatedStorage").Shared.Prices)` all work.
3. Write the player: one function that plays one whole game and returns numbers.
   ```lua
   return {
       players = { "beginner", "average", "good" },
       columns = { "minutes", "cash_left" },
       run = function(seed: number, who: string)
           local random = Random.new(seed)
           -- buy, fight, wait, sell .. with the game's own modules; count the seconds instead of waiting for them
           return { minutes = seconds / 60, cash_left = cash }
       end,
   }
   ```
4. `playtest run sim/player`.

Rules must live in modules that do not touch the engine. If a price is worked out inside a server script between two `Instance.new`, move it into a module first: the game
and the simulator then use the same one.

### What the simulator gives a module
`Vector3`, `Vector2`, `Color3`, `Random`, `game:GetService(..)` and `script` for `require`, and silent stand-ins for data such as `Enum` and `UDim2`. Vectors are double
precision, and `Random.new(seed)` gives other numbers than Roblox does (the same ones on every system). Everything else, `workspace` parts, `task`, players, data stores, is
missing on purpose: a rule that needs it should stop with an error, not be played wrong.

## How far to trust it
- Prices, damage, incomes: they are your game's own code.
- "Is this change longer or shorter?": very well, the same player makes the same mistakes on both sides.
- "How many minutes will people play?": only as well as the player imitates people. Time one real run, compare, change the player's pace, not the game's numbers.
- Whether it is fun: no.

## Use as a library
`Sources` (modules of a game), `Sim` (one engine), `runs::play` (many runs over threads) and `stats::Paired` are public; native Rust can take the place of a hot Luau module with
`Sim::on_load` and `Sim::replace`.

## Licence
MIT. Luau is © Roblox Corporation (MIT), embedded through [mlua](https://github.com/mlua-rs/mlua) (MIT). Not affiliated with Roblox.
