-- Reading the declarations other plugins publish for nature: fields by
-- dotted path, measures built from fields, and field conditions. Nothing
-- here names a kind; the kinds and fields come from the data files
-- (keep_clear.json, stand_on.json; docs/nature.md).
--
--   local rules = require("plants/rules")
--   rules.field(t, path) -> any            t's value at a dotted path ("profile.sidewalk")
--   rules.measure(t, m) -> number          a measure read off t (see below), 0 when unreadable
--   rules.matches(t, when, unless) -> boolean
--       every `when` field equals its value (or one of a list of values),
--       and no `unless` field does
--
-- A measure is a number; a field path (a non-number reads as 0);
-- {field = path, ["or"] = number} (a non-number reads as the `or`); or
-- {sum = {{coef, measure, measure, ...}, ...}, plus = number}: the sum of
-- each term's coefficient times its measures, plus `plus`.
local M = {}

function M.field(t, path)
	local at = t
	for part in string.gmatch(path, "[^%.]+") do
		if type(at) ~= "table" then
			return nil
		end
		at = at[part]
	end
	return at
end

function M.measure(t, m): number
	if type(m) == "number" then
		return m
	elseif type(m) == "string" then
		local x = M.field(t, m)
		return if type(x) == "number" then x else 0
	elseif type(m) == "table" then
		if m.field then
			local x = M.field(t, m.field)
			return if type(x) == "number" then x else (m["or"] or 0)
		end
		local total = m.plus or 0
		for _, term in m.sum or {} do
			local product = term[1] or 0
			for i = 2, #term do
				product *= M.measure(t, term[i])
			end
			total += product
		end
		return total
	end
	return 0
end

local function equals(x, want)
	if type(want) == "table" then
		for _, w in want do
			if x == w then
				return true
			end
		end
		return false
	end
	return x == want
end

function M.matches(t, when, unless)
	for path, want in when or {} do
		if not equals(M.field(t, path), want) then
			return false
		end
	end
	for path, want in unless or {} do
		if equals(M.field(t, path), want) then
			return false
		end
	end
	return true
end

return M
