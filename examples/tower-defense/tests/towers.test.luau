local TowerConfig = require("@shared/TowerConfig")
local TowerMath = require("@shared/TowerMath")
local WaveConfig = require("@shared/WaveConfig")

local test, expect = zune.testing.test, zune.testing.expect

test("a level makes a tower stronger and the next one dearer", function()
	local tower = { kind = "archer", level = 1, at = 60 }
	local damage, price = TowerMath.damage(tower), TowerMath.level_price(tower)
	tower.level = 2
	expect(TowerMath.damage(tower) > damage).toBe(true)
	expect((TowerMath.level_price(tower) :: number) > (price :: number)).toBe(true)
end)

test("the last level has no price", function()
	expect(TowerMath.level_price({ kind = "archer", level = TowerConfig.archer.most_levels, at = 0 })).toBeNil()
end)

test("without a tower everything comes through", function()
	local _, cash, lost = TowerMath.fight({}, WaveConfig[1])
	expect(cash).toBe(0)
	expect(lost).toBe(8)
end)

test("two archers hold the first wave", function()
	local towers = { { kind = "archer", level = 1, at = 50 }, { kind = "archer", level = 1, at = 70 } }
	local _, cash, lost = TowerMath.fight(towers, WaveConfig[1])
	expect(lost).toBe(0)
	expect(cash).toBe(8 * 7)
end)
