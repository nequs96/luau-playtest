-- Notes real time, and chance that the suite has not seeded itself: the next run of such a suite may come out otherwise.
local note, seed = ...
local random, randomseed = math.random, math.randomseed
randomseed(seed)
local first = random()
randomseed(seed)
local seeded = false
-- Whether nobody has drawn yet is seen by drawing once: `math.random` itself stays as fast as it is.
local function look()
	if not seeded and random() ~= first then
		note("chance without a seed")
	end
	seeded = true
end
math.randomseed = function(...)
	look()
	return randomseed(...)
end
for _, name in { "clock", "time", "date" } do
	local real = os[name]
	os[name] = function(...)
		note("real time: os." .. name)
		return real(...)
	end
end
return look
