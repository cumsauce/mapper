-- Helpers the nature tests share: clearing the map, writing plantings,
-- reading the published plants, short text and warnings.
local M = {}

-- Deletes everything on the map.
function M.clear()
	for _, e in map.list() do
		map.delete(e.id)
	end
end

-- A value as short text, for failure messages.
function M.show(v)
	if type(v) ~= "table" then
		return tostring(v)
	end
	local parts = {}
	for k, x in v do
		local key = if type(k) == "number" then "" else tostring(k) .. "="
		table.insert(parts, key .. M.show(x))
	end
	return "{" .. table.concat(parts, ", ") .. "}"
end

function M.starts(text, prefix)
	return string.sub(text, 1, #prefix) == prefix
end

-- Fails when the generators warn; returns the (empty) warnings.
function M.no_warnings(context)
	local warnings = generated.warnings()
	assert(#warnings == 0, (if context then context .. ": " else "") .. table.concat(warnings, " | "))
	return warnings
end

-- Writes a planting entity `id` with the given kind fields (and entity fields).
function M.planting(id, kind, extra)
	local e = { id = id, kind = kind }
	kind.type = "planting"
	for key, v in extra or {} do
		e[key] = v
	end
	map.put(e)
end

-- The published plants of one planting (or of every one).
function M.plants(owner)
	local out = {}
	for _, p in generated.data("plants") or {} do
		if owner == nil or p.owner == owner then
			out[#out + 1] = p
		end
	end
	return out
end

function M.apart(a, b)
	return math.sqrt((a.at[1] - b.at[1]) ^ 2 + (a.at[3] - b.at[3]) ^ 2)
end

return M
