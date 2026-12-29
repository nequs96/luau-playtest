--[[ Somebody who plays the tower defense from the first wave to the last or until the lives are gone. Prices and fights are the game's; here is only what a
person does: what they build, how much money they forget about, how well they place a tower. ]]
local GameConfig = require("@shared/GameConfig")
local TowerConfig = require("@shared/TowerConfig")
local TowerMath = require("@shared/TowerMath")
local WaveConfig = require("@shared/WaveConfig")

local WHO = {
	-- `sense` = how often the best buy is taken and not just any; `keeps` = share of the money that stays in the pocket; `aim` = studs a tower stands off the middle.
	beginner = { sense = 0.3, keeps = 0.35, aim = 45, seconds = 9 },
	average = { sense = 0.65, keeps = 0.15, aim = 30, seconds = 6 },
	expert = { sense = 0.95, keeps = 0, aim = 12, seconds = 3 },
}

-- Everything that can be bought now: { price, worth a second, buy() }.
local function offers(towers: { any }, player: any, random: any): { any }
	local list = {}
	local function worth(kind: string, level: number): number
		local row = TowerConfig[kind]
		return TowerMath.damage({ kind = kind, level = level, at = 0 }) * row.rate * row.splash * (1 + 2 * (row.slow or 0))
	end
	if #towers < GameConfig.spots then
		for kind, row in TowerConfig do
			table.insert(list, {
				name = kind,
				price = row.price,
				worth = worth(kind, 1),
				buy = function()
					local at = GameConfig.road / 2 + random:NextNumber(-player.aim, player.aim)
					table.insert(towers, { kind = kind, level = 1, at = at })
				end,
			})
		end
	end
	for i, tower in towers do
		local price = TowerMath.level_price(tower)
		if price then
			table.insert(list, {
				name = `{i}`,
				price = price,
				worth = worth(tower.kind, tower.level + 1) - worth(tower.kind, tower.level),
				buy = function()
					tower.level += 1
				end,
			})
		end
	end
	-- `for .. in` goes through a table of names in no promised order: without this the same seed could be another game.
	table.sort(list, function(a, b)
		return a.name < b.name
	end)
	return list
end

local function run(seed: number, who: string): { [string]: number }
	local player = assert(WHO[who], `no player {who}`)
	local random = Random.new(seed)
	local towers, cash, lives, seconds, reached = {}, GameConfig.start_cash, GameConfig.lives, 0, 0
	for number, wave in WaveConfig do
		reached = number
		seconds += GameConfig.pause
		while true do
			local can = {}
			for _, offer in offers(towers, player, random) do
				if offer.price <= cash * (1 - player.keeps) then
					table.insert(can, offer)
				end
			end
			if #can == 0 then
				break
			end
			local choice = can[random:NextInteger(1, #can)]
			if random:NextNumber() < player.sense then
				for _, offer in can do
					if offer.worth / offer.price > choice.worth / choice.price then
						choice = offer
					end
				end
			end
			choice.buy()
			cash -= choice.price
			seconds += player.seconds
		end
		local took, brought, lost = TowerMath.fight(towers, wave)
		seconds += took
		cash += brought + GameConfig.wave_bonus * number
		lives -= lost
		if lives <= 0 then
			break
		end
	end
	return {
		won = if lives > 0 then 1 else 0,
		wave = reached,
		minutes = seconds / 60,
		lives = math.max(0, lives),
		towers = #towers,
		cash_left = cash,
	}
end

return { players = { "beginner", "average", "expert" }, columns = { "won", "wave", "minutes", "lives", "towers", "cash_left" }, run = run }
