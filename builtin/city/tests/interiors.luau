-- Interiors: handrails and furniture only when asked, routes kept open, and
-- the same interior always building the same.
local t = require("test/buildings")

local function house(interior, floors)
	t.put({
		type = "building",
		interior = interior,
		footprint = t.HOUSE,
		facade = { floors = floors, shopfront = false },
	}, "h", "block")
end

-- What the generators make of a house, sorted by ID, and their warnings.
local function built(interior, floors)
	house(interior, floors)
	local warnings = require("test/common").problems(generated.warnings())
	generated.meshes({ entity = "h" })
	local parts = generated.entities()
	table.sort(parts, function(a, b)
		return a.id < b.id
	end)
	return parts, warnings
end

-- How many vertices are drawn in `material`.
local function vertices(parts, material)
	local n = 0
	for _, e in parts do
		if e.kind.type == "mesh_patch" and e.kind.material == material then
			n += #e.kind.vertices
		end
	end
	return n
end

-- Everything not drawn in `material`, by what it is rather than by id.
local function without(parts, material)
	local out = {}
	for _, e in parts do
		if not (e.kind.type == "mesh_patch" and e.kind.material == material) then
			table.insert(out, e.kind)
		end
	end
	return out
end

local function contains(list, kind)
	for _, k in list do
		if t.same(k, kind) then
			return true
		end
	end
	return false
end

return {
	handrails_follow_the_stair_only_when_asked = function()
		local plain, warnings = built({}, 3)
		assert(#warnings == 0, t.show(warnings))
		assert(vertices(plain, t.RAIL) == 0, "rails unasked")
		local railed, warnings2 = built({ handrails = true }, 3)
		assert(#warnings2 == 0, t.show(warnings2))
		local n = vertices(railed, t.RAIL)
		assert(n > 200, `{n} rail vertices`)
		local rail
		for _, e in railed do
			if e.kind.material == t.RAIL then
				rail = e
				break
			end
		end
		assert(rail and rail.group == "block", `rail group {rail and rail.group}`)
		-- Nothing else changed. Patches are numbered in the order their
		-- materials were first drawn, so the rails shift the numbers of those
		-- after them: compare them in any order.
		local a, b = without(plain, t.RAIL), without(railed, t.RAIL)
		assert(#a == #b, `{#a} parts, then {#b}`)
		for _, kind in a do
			assert(contains(b, kind), `changed: {kind.type} {kind.material}`)
		end
	end,

	furniture_fills_rooms_without_cutting_any_off = function()
		local bare = built({}, 2)
		assert(vertices(bare, t.WOOD) == 0, "furniture unasked")
		local furnished, warnings = built({ furniture = true, handrails = true }, 2)
		-- No room or stair became unreachable.
		assert(#warnings == 0, t.show(warnings))
		local n = vertices(furnished, t.WOOD)
		assert(n >= 3 * 24, `{n} wood vertices`)
		local before = #without(bare, t.WOOD)
		assert(before + 2 == #furnished, `{#furnished} parts, not {before} + 2: only the wood and the rails are new`)
	end,

	furniture_keeps_every_route_open_in_a_tight_plan = function()
		-- Two rooms 1.9 m wide each side of a wall, and a door by the corner
		-- a bed would take: whatever is placed, both can still be reached.
		local parts, warnings = built({
			furniture = true,
			plans = {
				{
					walls = {
						{ from = { 0.25, 4 }, to = { 15.75, 4 }, doors = { 1.2 } },
						{ from = { 2.5, 4 }, to = { 2.5, 13.75 }, doors = { 5 } },
					},
					rooms = { { 8, 2 }, { 1.4, 9 }, { 8, 9 } },
				},
			},
		}, 1)
		assert(#warnings == 0, t.show(warnings))
		assert(vertices(parts, t.WOOD) > 0, "no furniture")
	end,

	the_same_interior_builds_the_same_building = function()
		local one = { furniture = true, handrails = true }
		local a = built(one, 3)
		map.delete("h")
		local b = built(table.clone(one), 3)
		assert(#a == #b, `{#a} parts, then {#b}`)
		for i = 1, #a do
			assert(t.same(a[i], b[i]), `part {a[i].id} differs from {b[i].id}`)
		end
	end,
}
