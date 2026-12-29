-- `zune.testing` as the suites of tools/tests use it: `test` (runs at once, as in zune), `expect(..).toBe / toBeNil / toBeDefined / toThrow`, `.never`.
local done, only = ...
local function show(v: any): string
	return if type(v) == "string" then string.format("%q", v) else tostring(v)
end
local function expect(value: any): any
	local function side(want: boolean): any
		local function check(ok: boolean, text: string)
			if ok ~= want then
				error(`expected {show(value)} {if want then "" else "not "}{text}`, 3)
			end
		end
		return {
			toBe = function(other: any)
				check(value == other, `to be {show(other)}`)
			end,
			toBeNil = function()
				check(value == nil, "to be nil")
			end,
			toBeDefined = function()
				check(value ~= nil, "to be defined")
			end,
			toThrow = function(text: string?)
				local ok, err = pcall(value)
				check(not ok and (text == nil or string.find(tostring(err), text, 1, true) ~= nil), `to throw {text or ""}`)
			end,
		}
	end
	local out = side(true)
	out.never = side(false)
	return out
end
return {
	test = function(name: string, body: () -> ())
		if only == nil or string.find(name, only, 1, true) then
			local ok, err = pcall(body)
			done(name, ok, if ok then "" else tostring(err))
		end
	end,
	expect = expect,
}
