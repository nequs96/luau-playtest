--- Towers by name. `range` in studs, `rate` in shots a second; each level multiplies damage by `grow` and costs `level_price` more than the one before.
return {
	archer = { price = 100, damage = 6, rate = 1.5, range = 14, splash = 1, level_price = 90, grow = 1.6, most_levels = 5 },
	cannon = { price = 260, damage = 22, rate = 0.5, range = 12, splash = 3, level_price = 220, grow = 1.6, most_levels = 5 },
	frost = { price = 180, damage = 2, rate = 1, range = 13, splash = 2, slow = 0.35, level_price = 150, grow = 1.4, most_levels = 3 },
}
