--[[ The rules of a fight without any drawing: the game's server uses the same functions, and so does the simulated player. ]]
local EnemyConfig = require("@shared/EnemyConfig")
local GameConfig = require("@shared/GameConfig")
local TowerConfig = require("@shared/TowerConfig")

export type Tower = { kind: string, level: number, at: number } -- `at`: studs along the road

local TowerMath = {}
local TICK = 0.1

function TowerMath.damage(tower: Tower): number
	local row = TowerConfig[tower.kind]
	return row.damage * row.grow ^ (tower.level - 1)
end

--- What the next level costs, nil at the last one.
function TowerMath.level_price(tower: Tower): number?
	local row = TowerConfig[tower.kind]
	return if tower.level < row.most_levels then row.level_price * tower.level else nil
end

--[[ One wave against these towers: seconds it takes, cash for what falls, lives lost. ]]
function TowerMath.fight(towers: { Tower }, wave: { { any } }): (number, number, number)
	local coming, from = {}, 0
	for _, group in wave do
		local enemy = EnemyConfig[group[1]]
		for i = 1, group[2] do
			table.insert(coming, { row = enemy, hp = enemy.hp, at = -enemy.speed * (from + (i - 1) * group[3]) })
		end
		from += group[2] * group[3]
	end
	local ready = table.create(#towers, 0)
	local seconds, cash, lost = 0, 0, 0
	while #coming > 0 do
		seconds += TICK
		for i, tower in towers do
			local row = TowerConfig[tower.kind]
			ready[i] -= TICK
			local shots = if ready[i] <= 0 then row.splash else 0
			-- The one that is furthest along the road first; `coming` is kept in that order.
			for _, enemy in coming do
				if shots == 0 then
					break
				elseif enemy.hp > 0 and enemy.at >= 0 and math.abs(enemy.at - tower.at) <= row.range then
					enemy.hp -= TowerMath.damage(tower)
					enemy.slowed = math.max(enemy.slowed or 0, row.slow or 0)
					shots -= 1
					ready[i] = 1 / row.rate
				end
			end
		end
		for i = #coming, 1, -1 do
			local enemy = coming[i]
			enemy.at += enemy.row.speed * (1 - (enemy.slowed or 0)) * TICK
			if enemy.hp <= 0 then
				cash += enemy.row.reward
				table.remove(coming, i)
			elseif enemy.at >= GameConfig.road then
				lost += enemy.row.hurt
				table.remove(coming, i)
			end
		end
		table.sort(coming, function(a, b)
			return a.at > b.at
		end)
	end
	return seconds, cash, lost
end

return TowerMath
