---
name: playtest
description: Simulates whole runs of a Roblox / Luau game on its real rules with the `playtest` program, to measure and tune balance - how long the game and each stage take, where players run out of money or things to buy, whether a price or a stat is too strong, whether a change really does something. Use when somebody asks about balance, pacing, economy, prices, difficulty, wave or stage length, "is this too expensive", "how long does it take to finish", wants to try other numbers, or wants Luau unit tests run without Roblox Studio. Not for looks, physics or feel.
---

# Playtests of a Luau game without the game

`playtest` loads the game's modules from their files into a Luau engine; a simulated player in Luau (`playtest/player.luau`) plays whole runs. `playtest help` lists all commands.

## 0. Is it there?
`playtest help`. If not: `git clone https://github.com/nequs96/luau-playtest`, then from inside that folder `cargo install --path . --locked` (needs Rust and a C++ compiler; ask the user before
you install either).

## 1. First time in a game
1. Read how the game keeps its numbers and rules: configs, math modules, the services that use them. List what decides a run: income, prices, damage, health, waves, stages, upgrades.
2. `playtest init`, then fill in `[modules]` (and `[tree]` if the game requires by instance).
3. If a rule sits inside a server script, propose moving it into a module that both use. Never copy a rule or a price into the player: a copy goes stale in silence, and then every result is wrong.
4. Write the player (next section), run `playtest run sim/player --seeds 1-8`, and check one run by hand against the configs: is the income of the first minute right? the first purchase possible then?
5. Put one or two commands under `[check]` and `playtest check --write`, so that a later change shows what it moved.

## 2. The simulated player
One function `run(seed, who)` plays one whole game and returns numbers. Look at `examples/tower-defense/playtest/player.luau` in the repository.
- **Time is counted**, never waited for. Count what people really spend time on: walking, menus, looking around, waiting for money. Leaving these out makes every game look too short.
- **All chance from `Random.new(seed)`**, and lists sorted before you choose from them: `for .. in` over names has no fixed order. The same seed must be the same run.
- **Kinds of players** differ in how they decide (how often the best buy, how much money they forget, how fast they walk), not in cheats.
- **Return what the question needs**: minutes per stage, when each thing was bought, longest time without anything to buy, lives left, won or not. Give `columns` for the order.
- A run that cannot end must stop by itself after some hours of game time and say so in a number (`stuck = 1`).
- Compare with a person as soon as you can: ask the user for one timed run, or take analytics, and change the player's pace until it fits. Until then say that absolute minutes are a guess.

## 3. Answering a question
- "How long / where does it hurt": `playtest run sim/player --seeds 1-64`. Look at p10 and p90, not only at the median.
- "What if": `playtest compare sim/player --seeds 1-64 --set shared/TowerConfig.archer.price=old*1.2`. Read the last column. "not clear" is an answer: say it, or take as many seeds as it asks for.
  Never compare two medians of separate runs by eye.
- "What did my change do": `playtest compare sim/player --at HEAD` (before = the last commit, after = the files now).
- Searching a number: try a few with `--set`, keep the same seeds, narrow down, then confirm the winner with other seeds (`--seeds 1001-1128`), because a search also finds luck.
- Many numbers at once: with twenty rows one is "clear" by chance. Believe what you had a reason to expect, check the rest with new seeds.

## 4. Telling the user
A short table with before, after and how sure; then what you recommend; then what the simulation cannot know (fun, looks, how real people behave). Do not write numbers into the game before the user agrees.

## Unit tests
`playtest test` runs `*.test.luau` from the folders of `[test]` (`zune.testing.test`, `expect(..).toBe / toBeNil / toBeDefined / toThrow`, `.never`); `--changed` after an edit, everything before a release.
