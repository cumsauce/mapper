-- Clearing what a `city_fill` made before it fills again: every entity in its
-- group, and the junctions where the group's own streets (a suburb's
-- cul-de-sacs, `<group>-cul-N`) met a road outside it. Such a junction keeps
-- only the two halves of the road it split; they are joined back into one
-- (`ops/edit` join, only when they still match in every way), so no
-- through-node of degree two is left behind.
--   local clear = require("lot/clear")
--   clear(group) or clear.group(group)   deletes the group, rejoins its junctions
--   clear.ends(group, entities)          the junctions its streets end on
--   clear.rejoin(nodes)                  rejoins the road at those still there
local edit = require("ops/edit")
local net = require("ops/net")
local v = require("@std/vec")

-- Drops the joined road's via point at `at` when it lies on the straight
-- line between its neighbours: the join adds it, the road never had it.
local function straighten(id, at)
	local e = map.get(id)
	if not e then
		return
	end
	local k = e.kind
	local function node_at(name)
		local n = name and map.get(name)
		return n and n.transform.translation
	end
	local first, last = node_at(k.from), node_at(k.to)
	local via = k.via or {}
	if not first or not last then
		return
	end
	for i, p in via do
		if math.abs(p[1] - at[1]) < 1e-3 and math.abs(p[3] - at[3]) < 1e-3 then
			local before = if i > 1 then via[i - 1] else first
			local after = if i < #via then via[i + 1] else last
			local a, b, q = { before[1], before[3] }, { after[1], after[3] }, { p[1], p[3] }
			local ab = v.sub(b, a)
			local long = v.length(ab)
			if long > 1e-6 then
				local off = math.abs(v.cross(ab, v.sub(q, a))) / long
				local t = v.dot(v.sub(q, a), ab) / (long * long)
				local y = before[2] + (after[2] - before[2]) * t
				if off < 0.05 and t > 0 and t < 1 and math.abs(p[2] - y) < 0.05 then
					local kept = {}
					for j, x in via do
						if j ~= i then
							kept[#kept + 1] = x
						end
					end
					k.via = net.list(kept)
					map.put(e)
				end
			end
			return
		end
	end
end

local M = {}

-- Rejoins the road at each junction of `nodes` that still exists: one no
-- road uses any more goes, and one where only the two halves of a road it
-- split meet is joined back (only when they match in every way).
function M.rejoin(nodes)
	for _, node in nodes do
		local e = map.get(node)
		if e and e.kind.type == "road_node" then
			local legs = edit.legs(node)
			if #legs == 0 then
				map.delete(node)
			elseif #legs == 2 then
				local at = e.transform.translation
				local kept = edit.join(node, { tidy = true })
				if kept then
					straighten(kept, { at[1], at[2], at[3] })
				end
			end
		end
	end
end

-- The junctions the group's own streets (`<group>-cul-N`) end on.
function M.ends(group, roads)
	local prefix = `{group}-cul`
	local ends, seen = {}, {}
	for _, e in roads do
		if e.group == group and e.kind.type == "road" then
			for _, n in { e.kind.from, e.kind.to } do
				if type(n) == "string" and string.sub(n, 1, #prefix) == prefix and not seen[n] then
					seen[n] = true
					ends[#ends + 1] = n
				end
			end
		end
	end
	return ends
end

function M.group(group)
	local ends = M.ends(group, map.list("road"))
	for _, e in map.list() do
		if e.group == group then
			map.delete(e.id)
		end
	end
	M.rejoin(ends)
end

-- Called as a function, it clears a group.
return setmetatable(M, {
	__call = function(_, group)
		M.group(group)
	end,
})
