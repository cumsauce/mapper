-- The road editing ops: `road_remove`, `road_split`, `road_join` and
-- `road_edit`.
local t = require("test/streets")
local road, show = t.road, t.show

-- The IDs of every entity of a kind, sorted.
local function ids_of(kind)
	local out = {}
	for _, e in map.list(kind) do
		table.insert(out, e.id)
	end
	table.sort(out)
	return out
end

-- An entity's kind data.
local function data(id)
	local e = map.get(id)
	assert(e, `no entity {id}`)
	return e.kind
end

-- The intersection at plan {x, z}.
local function node_at(x, z)
	for _, e in map.list("road_node") do
		local p = e.transform.translation
		if math.abs(p[1] - x) < 0.1 and math.abs(p[3] - z) < 0.1 then
			return e.id
		end
	end
	error(`no intersection at {x}, {z}`)
end

local function same(a, b)
	return table.concat(a, ",") == table.concat(b, ",")
end

-- The network has `n` roads and no warnings.
local function sound(n)
	local net = t.net()
	if n then
		assert(#net.roads == n, `{#net.roads} roads in the network`)
	end
	assert(#net.warnings == 0, show(net.warnings))
end

return {
	removing_a_crossing_road_rejoins_the_one_it_crossed = function()
		t.shape({
			road("a", { { -50, 0, 0 }, { 50, 0, 0 } }),
			road("b", { { 0, 0, -50 }, { 0, 0, 50 } }),
		})
		assert(#ids_of("road") == 4, show(ids_of("road")))
		local west, east = node_at(-50, 0), node_at(50, 0)
		map.shape({ op = "road_remove", ids = { "b-1", "b-2" } })
		assert(same(ids_of("road"), { "a-1" }), show(ids_of("road")))
		local nodes = { west, east }
		table.sort(nodes)
		assert(same(ids_of("road_node"), nodes), show(ids_of("road_node")))
		local a = data("a-1")
		assert(a.from == west, `from {a.from}`)
		assert(a.to == east, `to {a.to}`)
		sound(1)
	end,

	split_then_join_gives_back_one_road = function()
		t.shape({ road("a", { { -50, 0, 0 }, { 50, 0, 0 } }) })
		local before = data("a-1")
		map.shape({ op = "road_split", id = "a-1", at = { 10, 0 }, control = "stop" })
		local node = node_at(10, 0)
		assert(data(node).control == "stop", `control {data(node).control}`)
		-- The second piece is named after the first, as `road` splits roads.
		assert(same(ids_of("road"), { "a-1", "a-1-1" }), show(ids_of("road")))
		assert(data("a-1").to == node, "first piece does not end at the split")
		assert(data("a-1-1").from == node, "second piece does not start at the split")
		assert(data("a-1-1").to == before.to, "second piece lost the old end")
		sound(2)
		map.shape({ op = "road_join", at = { 10, 0 } })
		assert(same(ids_of("road"), { "a-1" }), show(ids_of("road")))
		assert(not map.has(node), "split node kept")
		local after = data("a-1")
		assert(after.from == before.from, `from {after.from}`)
		assert(after.to == before.to, `to {after.to}`)
		sound(1)
	end,

	editing_a_roads_points_snaps_it_and_keeps_its_id = function()
		t.shape({
			road("a", { { -50, 0, 0 }, { 50, 0, 0 } }),
			road("b", { { 0, 0, -50 }, { 0, 0, 50 } }),
			{ op = "road", id = "c", preset = "avenue", points = { { 20, 0, 80 }, { 80, 0, 80 } } },
		})
		local old_start = node_at(20, 80)
		local south = node_at(0, 50)
		map.shape({ op = "road_edit", id = "c-1", points = { { 1, 0, 52 }, { 80, 0, 80 } } })
		local c = data("c-1")
		assert(c.from == south, `from {c.from}`)
		-- Its old start is no longer used.
		assert(not map.has(old_start), "old start kept")
		assert(c.profile.lanes_forward == 2, `lanes {c.profile.lanes_forward}`)
		local cs = 0
		for _, id in ids_of("road") do
			if t.starts(id, "c") then
				cs += 1
			end
		end
		assert(cs == 1, `{cs} c roads`)
		-- Fields alone change in place.
		map.shape({ op = "road_edit", id = "c-1", name = "Mill Lane", preset = "street", profile = { parking = 2 } })
		assert(map.get("c-1").name == "Mill Lane", map.get("c-1").name)
		c = data("c-1")
		assert(c.profile.lanes_forward == 1, `lanes {c.profile.lanes_forward}`)
		assert(c.profile.parking == 2, `parking {c.profile.parking}`)
		sound()
	end,

	removing_a_highway_removes_its_ramps = function()
		t.shape({
			{ op = "road", id = "hw", preset = "highway", points = { { -300, 0, 0 }, { 300, 0, 0 } } },
			{ op = "road", id = "over", points = { { 0, 7, -150 }, { 0, 7, 150 } } },
			{ op = "road_interchange", id = "x", highway = "hw-1", cross = "over-1" },
		})
		assert(#ids_of("road") > 4, show(ids_of("road")))
		map.shape({ op = "road_remove", ids = { "hw-1" } })
		-- The ramps went, and the cross road is one road again.
		assert(same(ids_of("road"), { "over-1" }), show(ids_of("road")))
		assert(#ids_of("road_node") == 2, show(ids_of("road_node")))
		sound()
	end,

	road_edits_refuse_what_they_cannot_do = function()
		t.shape({
			road("a", { { -50, 0, 0 }, { 50, 0, 0 } }),
			road("b", { { 0, 0, 0 }, { 0, 0, 50 } }),
		})
		local e = t.fails({ op = "road_remove", ids = { "nope" } })
		assert(t.has(e, "no road `nope`"), e)
		e = t.fails({ op = "road_split", id = "nope", at = { 0, 0 } })
		assert(t.has(e, "no road"), e)
		e = t.fails({ op = "road_edit", id = "nope", name = "x" })
		assert(t.has(e, "no road"), e)
		e = t.fails({ op = "road_join", at = { 0, 0 } })
		assert(t.has(e, "3 road ends"), e)
		-- Removing the branch by where it is rejoins the road it left.
		map.shape({ op = "road_remove", at = { 0, 30 } })
		assert(same(ids_of("road"), { "a-1" }), show(ids_of("road")))
		assert(#ids_of("road_node") == 2, show(ids_of("road_node")))

		-- Different profiles join only when forced.
		t.clear()
		t.shape({
			road("a", { { -50, 0, 0 }, { 0, 0, 0 } }),
			{ op = "road", id = "c", preset = "avenue", points = { { 0, 0, 0 }, { 50, 0, 0 } } },
		})
		e = t.fails({ op = "road_join", at = { 0, 0 } })
		assert(t.has(e, "different profiles"), e)
		map.shape({ op = "road_join", at = { 0, 0 }, force = true })
		assert(same(ids_of("road"), { "a-1" }), show(ids_of("road")))
		local lanes = data("a-1").profile.lanes_forward
		assert(lanes == 1, `lanes {lanes}`)
	end,

	removing_a_crossing_road_joins_roads_that_build_alike = function()
		-- `c` has its own radius and spiral and runs the other way, but on
		-- straight from `a`: joined, they build as they did apart.
		local function cross(c)
			t.clear()
			t.shape({
				road("a", { { -50, 0, 0 }, { 0, 0, 0 } }),
				c,
				road("b", { { 0, 0, -50 }, { 0, 0, 50 } }),
			})
			map.shape({ op = "road_remove", ids = { "b-1", "b-2" } })
			return ids_of("road")
		end
		local left = cross({ op = "road", id = "c", radius = 80, spiral = 20, points = { { 50, 0, 0 }, { 0, 0, 0 } } })
		assert(same(left, { "a-1" }), show(left))
		assert(#ids_of("road_node") == 2, show(ids_of("road_node")))
		sound(1)
		-- A bend at the old intersection would round with `a`'s radius, not
		-- `c`'s: they stay apart.
		left = cross({ op = "road", id = "c", radius = 80, points = { { 0, 0, 0 }, { 50, 0, 30 } } })
		assert(same(left, { "a-1", "c-1" }), show(left))
		-- So do roads of other names, on signs and addresses.
		left = cross({ op = "road", id = "c", name = "Mill Lane", points = { { 0, 0, 0 }, { 50, 0, 0 } } })
		assert(same(left, { "a-1", "c-1" }), show(left))
		sound(2)
	end,
}
