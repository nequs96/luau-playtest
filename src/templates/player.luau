--[[ A simulated player. `run` plays ONE whole game and returns what is worth knowing about it, as numbers with names.
Use the game's own modules for every price and rule; only what a person decides (what to buy, how fast, how well) is written here.
Time is counted, not waited for: `minutes += 0.5`. All chance comes from `Random.new(seed)`, so the same seed is the same game. ]]
-- local Prices = require("@shared/Prices")

local WHO = {
	beginner = { speed = 0.7 },
	average = { speed = 1 },
	good = { speed = 1.3 },
}

local function run(seed: number, who: string): { [string]: number }
	local random = Random.new(seed)
	local player = assert(WHO[who], `no player {who}`)
	local minutes = 10 / player.speed * random:NextNumber(0.9, 1.1)
	return { minutes = minutes }
end

return { players = { "beginner", "average", "good" }, columns = { "minutes" }, run = run }
