-- One changed number over a module of the game (`Sources::set`): a copy of its table, the real one stays as it is.
local function copy(value: any): any
	if type(value) ~= "table" then
		return value
	end
	local out = {}
	for key, item in value do
		out[key] = copy(item)
	end
	return setmetatable(out, getmetatable(value))
end
local module = copy(require(MODULE))
local keys: { any } = { KEYS }
local at = module
for i = 1, #keys - 1 do
	at = at[keys[i]]
	assert(type(at) == "table", `--set {CHANGE}: no table at "{keys[i]}"`)
end
local last = keys[#keys]
local old: any = at[last]
assert(old ~= nil, `--set {CHANGE}: there is no "{last}"`)
at[last] = (VALUE)
return module
