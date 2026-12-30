//! The example game through the library: what must hold for every game.
use luau_playtest::runs::{play, players, seeds};
use luau_playtest::{Settings, Sources, resolve};
use std::path::Path;
use std::sync::Arc;

fn game(sets: &[&str]) -> Arc<Sources> {
    let settings = Settings::read(&Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/tower-defense")).unwrap();
    let mut sources = Sources::load(&settings, None).unwrap();
    for set in sets {
        sources.set(set).unwrap();
    }
    Arc::new(sources)
}

#[test]
fn threads_and_kept_engines_change_nothing() {
    let (game, seeds) = ([game(&[])], seeds("1-6,40").unwrap());
    let who = players(&game[0], "sim/player").unwrap();
    assert_eq!(who, ["beginner", "average", "expert"]);
    let one = play(&game, "sim/player", &who, &seeds, 1, false).unwrap();
    assert_eq!(one.len(), 21);
    assert_eq!(one, play(&game, "sim/player", &who, &seeds, 4, false).unwrap());
    assert_eq!(one, play(&game, "sim/player", &who, &seeds, 3, true).unwrap());
}

#[test]
fn set_changes_one_game_and_not_the_other() {
    let games = [game(&[]), game(&["shared/GameConfig.start_cash=old*10", "shared/GameConfig.lives=old+80"])];
    let rows = play(&games, "sim/player", &["average".into()], &[1, 2, 3], 2, false).unwrap();
    let won = |game: usize| rows.iter().filter(|r| r.game == game).map(|r| r.values[3].1).sum::<f64>();
    assert_eq!(rows[0].values[3].0, "lives");
    assert!(won(1) > won(0), "{rows:?}");
}

#[test]
fn a_wrong_name_is_an_error_and_no_silent_nothing() {
    let mut sources = Sources::clone(&game(&[]));
    assert!(sources.set("shared/NoConfig.x=1").is_err());
    assert!(sources.set("shared/GameConfig").is_err());
    let typo = game(&["shared/GameConfig.start_csah=1"]);
    let error = play(&[typo], "sim/player", &["average".into()], &[1], 1, false).unwrap_err().to_string();
    assert!(error.contains("start_csah"), "{error}");
}

#[test]
fn modules_are_found_from_where_they_are_asked_for() {
    assert_eq!(resolve("shared/a/b", "@sim/x"), "sim/x");
    assert_eq!(resolve("shared/a/b", "./c"), "shared/a/c");
    assert_eq!(resolve("shared/a/b", "../c/d"), "shared/c/d");
    assert_eq!(resolve("shared/a", "@self/c"), "shared/a/c");
}

#[test]
fn require_by_instance_and_a_folder_with_init() {
    let mut sources = Sources { tree: vec![("ReplicatedStorage.Shared".into(), "shared".into())], ..Default::default() };
    sources.add("shared/Shop/init", "return { price = require(script.Prices).sword, tax = require(script.Parent.Tax) }".into());
    sources.add("shared/Shop/Prices", "return { sword = 5 }".into());
    sources.add("shared/Tax", "return 2".into());
    sources.add(
        "sim/player",
        r#"local Shop = require(game:GetService("ReplicatedStorage"):WaitForChild("Shared").Shop)
        return { run = function() return { cost = Shop.price + Shop.tax } end }"#
            .into(),
    );
    let rows = play(&[Arc::new(sources)], "sim/player", &["player".into()], &[1], 1, false).unwrap();
    assert_eq!(rows[0].values, [("cost".to_string(), 7.0)]);
}

#[test]
fn machine_code_does_not_change_a_number() {
    // Machine code comes to a function while it runs. Whatever comes out must be the same before and after, for vectors and the rest of fractions as well.
    let mut sources = Sources::default();
    sources.add(
        "sim/player",
        r#"
        local function work(i: number): number
            local a, b = vector.create(i % 97 - 40.3, i % 89 * 1.7, i % 83 / 3), vector.create(i % 7 + 0.1, i % 11 - 5.5, i % 13 * 0.7)
            local n = vector.normalize(vector.cross(a, b) + vector.create(0.1, 0.2, 0.3))
            return vector.magnitude(a) + vector.dot(n, b) + math.sin(i) * a.x + (i % 17) ^ 1.5 + (i * 1234.567) % 0.7
        end
        return { run = function()
            local first, changed = {}, 0
            for i = 1, 500 do
                first[i] = work(i)
            end
            for _ = 1, 3000 do
                for i = 1, 500 do
                    changed += if work(i) == first[i] then 0 else 1
                end
            end
            return { changed = changed }
        end }"#
            .into(),
    );
    let rows = play(&[Arc::new(sources)], "sim/player", &["player".into()], &[1, 2], 1, false).unwrap();
    assert!(rows.iter().all(|r| r.values == [("changed".to_string(), 0.0)]), "{rows:?}");
}

/// Such a module may change from the interpreter to machine code while it runs (src/rounding.rs): numbers of every size and sign.
/// `work` is a field, here and below: a short local function would be built into its caller, which is only called once and so never changes over.
#[test]
fn the_rest_after_a_power_of_two_is_the_same_either_way() {
    let mut sources = Sources::default();
    sources.add(
        "sim/player",
        "local M = {} function M.work(x: number): number return x % 1 + (x % 2) * 3 + (x % 8) * 5 + (x % 65536) * 7 + (x % 4294967296) * 11 end
        return { run = function()
            local numbers, first, changed = {}, {}, 0
            for i = 1, 1000 do numbers[i] = (i * 1234.567 + 1 / i) * 2 ^ (i // 2 % 128 - 64) * (if i % 2 == 0 then 1 else -1) end
            for i, x in numbers do first[i] = M.work(x) end
            for _ = 1, 5000 do for i, x in numbers do changed += if M.work(x) == first[i] then 0 else 1 end end
            return { changed = changed, sum = first[1] + first[500] + first[1000] }
        end }"
            .into(),
    );
    assert!(!sources.modules["sim/player"].rounds());
    let rows = play(&[Arc::new(sources)], "sim/player", &["player".into()], &[1], 1, false).unwrap();
    assert_eq!(rows[0].values[0], ("changed".to_string(), 0.0));
    assert!(rows[0].values[1].1 != 0.0);
}

#[test]
fn the_rest_of_a_division_alone_is_enough() {
    let mut sources = Sources::default();
    sources.add(
        "sim/player",
        "local M = {} function M.work(i: number): number return (i * 1234.567)%0.7 end
        return { run = function()
            local first, changed = {}, 0
            for i = 1, 500 do first[i] = M.work(i) end
            for _ = 1, 5000 do for i = 1, 500 do changed += if M.work(i) == first[i] then 0 else 1 end end
            return { changed = changed }
        end }"
            .into(),
    );
    let rows = play(&[Arc::new(sources)], "sim/player", &["player".into()], &[1], 1, false).unwrap();
    assert_eq!(rows[0].values, [("changed".to_string(), 0.0)]);
}
