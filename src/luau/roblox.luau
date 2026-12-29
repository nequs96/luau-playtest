-- Stand-ins for the parts of Roblox that modules with rules and numbers touch. Everything else is missing on purpose: a rule that needs the real engine should
-- fail here, not be played wrong. `node(name)` is what `script` is in the module `name`.
local globals: any, tree: { [string]: string }, modules: { [string]: boolean } = ...

-- `require(script.Parent.Prices)`, `require(game:GetService("ReplicatedStorage").Shared.Prices)`: places in the tree that know their module.
local node: (at: string) -> any
local methods = {}
function methods.WaitForChild(self: any, name: string): any
	return self[name]
end
function methods.FindFirstChild(self: any, name: string): any
	return self[name]
end
function methods.GetService(self: any, name: string): any
	return self[name]
end
local meta = {}
function meta.__index(self: any, key: string): any
	if methods[key] then
		return methods[key]
	elseif key == "Parent" then
		return node(string.match(self.__at, "^(.+)/[^/]*$") or "")
	elseif key == "Name" then
		return string.match(self.__at, "[^/]*$")
	end
	return node(`{self.__at}/{key}`)
end
function node(at: string): any
	return setmetatable({ __at = at, __module = if modules[at] then at else nil }, meta)
end
local place: (path: string) -> any
local place_meta = {}
function place_meta.__index(self: any, key: string): any
	if methods[key] then
		return methods[key]
	end
	local path = if self.__path == "" then key else `{self.__path}.{key}`
	return if tree[path] then node(tree[path]) else place(path)
end
function place(path: string): any
	return setmetatable({ __path = path }, place_meta)
end
globals.game = place("")
globals.workspace = place("Workspace")

-- Vectors in double precision (the real ones are single: a result can differ in the last digits).
local V3 = {}
local v3_meta = {}
local function v3(x: number?, y: number?, z: number?): any
	return setmetatable({ X = x or 0, Y = y or 0, Z = z or 0 }, v3_meta)
end
function v3_meta.__index(self: any, key: string): any
	if key == "Magnitude" then
		return math.sqrt(self.X * self.X + self.Y * self.Y + self.Z * self.Z)
	elseif key == "Unit" then
		return self / self.Magnitude
	end
	return V3[key]
end
function V3.Dot(a: any, b: any): number
	return a.X * b.X + a.Y * b.Y + a.Z * b.Z
end
function V3.Cross(a: any, b: any): any
	return v3(a.Y * b.Z - a.Z * b.Y, a.Z * b.X - a.X * b.Z, a.X * b.Y - a.Y * b.X)
end
function V3.Lerp(a: any, b: any, t: number): any
	return a + (b - a) * t
end
function v3_meta.__add(a: any, b: any): any
	return v3(a.X + b.X, a.Y + b.Y, a.Z + b.Z)
end
function v3_meta.__sub(a: any, b: any): any
	return v3(a.X - b.X, a.Y - b.Y, a.Z - b.Z)
end
function v3_meta.__mul(a: any, b: any): any
	if type(a) == "number" then
		return v3(a * b.X, a * b.Y, a * b.Z)
	elseif type(b) == "number" then
		return v3(a.X * b, a.Y * b, a.Z * b)
	end
	return v3(a.X * b.X, a.Y * b.Y, a.Z * b.Z)
end
function v3_meta.__div(a: any, b: number): any
	return v3(a.X / b, a.Y / b, a.Z / b)
end
function v3_meta.__unm(a: any): any
	return v3(-a.X, -a.Y, -a.Z)
end
function v3_meta.__eq(a: any, b: any): boolean
	return a.X == b.X and a.Y == b.Y and a.Z == b.Z
end
globals.Vector3 = { new = v3, zero = v3(), one = v3(1, 1, 1), xAxis = v3(1), yAxis = v3(0, 1), zAxis = v3(0, 0, 1) }
globals.Vector2 = {
	new = function(x: number?, y: number?): any
		return { X = x or 0, Y = y or 0 }
	end,
}
globals.Color3 = {
	new = function(r: number?, g: number?, b: number?): any
		return { R = r or 0, G = g or 0, B = b or 0 }
	end,
	fromRGB = function(r: number, g: number, b: number): any
		return { R = r / 255, G = g / 255, B = b / 255 }
	end,
	fromHex = function(hex: string): any
		local n = tonumber((string.gsub(hex, "#", "")), 16) or 0
		return { R = n // 65536 / 255, G = n // 256 % 256 / 255, B = n % 256 / 255 }
	end,
}
-- What a table of data may name without using it: `Enum.KeyCode.E`, `UDim2.new(..)`.
local anything: any
anything = setmetatable({}, {
	__index = function(): any
		return anything
	end,
	__call = function(): any
		return anything
	end,
})
for _, name in { "Enum", "CFrame", "UDim", "UDim2", "Font", "NumberRange", "NumberSequence", "ColorSequence", "NumberSequenceKeypoint", "ColorSequenceKeypoint", "TweenInfo", "BrickColor" } do
	globals[name] = anything
end

-- `Random.new(seed)`: the same numbers for the same seed on every system, but not those that Roblox gives (two generators of L'Ecuyer, 1988, taken together).
local Random = {}
Random.__index = Random
local M1, M2 = 2147483563, 2147483399
function Random.new(seed: number?): any
	local s = math.floor(seed or math.random(1, 2 ^ 31 - 1))
	local self = setmetatable({ a = s * 40014 % (M1 - 1) + 1, b = (s + 12345) * 40692 % (M2 - 1) + 1 }, Random)
	for _ = 1, 4 do
		self:NextNumber()
	end
	return self
end
function Random.NextNumber(self: any, low: number?, high: number?): number
	self.a = self.a * 40014 % M1
	self.b = self.b * 40692 % M2
	local u = ((self.a - self.b) % (M1 - 1)) / (M1 - 1)
	return (low or 0) + u * ((high or 1) - (low or 0))
end
function Random.NextInteger(self: any, low: number, high: number): number
	return low + math.floor(self:NextNumber() * (high - low + 1))
end
function Random.Shuffle(self: any, list: { any })
	for i = #list, 2, -1 do
		local j = self:NextInteger(1, i)
		list[i], list[j] = list[j], list[i]
	end
end
globals.Random = Random
return node
