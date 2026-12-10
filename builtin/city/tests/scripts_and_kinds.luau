-- Scripts build with the plugin's kinds inside the sandbox, and reading a
-- plugin kind fills in its defaults.
local t = require("test/shapes")

local function terrace(args)
	for i = 1, args.count do
		map.put({
			id = `{args.id}-{i}`,
			transform = { translation = { i * 9, 0, 0 } },
			kind = { type = "building", footprint = { { 0, 0 }, { 8, 0 }, { 8, 8 }, { 0, 8 } } },
		})
	end
end

-- Every entity as `id@revision` with its kind's type, sorted.
local function snapshot()
	local out = {}
	for _, e in map.list() do
		out[#out + 1] = `{e.id}@{e.revision}:{e.kind.type}`
	end
	table.sort(out)
	return table.concat(out, ",")
end

return {
	a_script_builds_with_the_same_primitives_and_is_boxed_in = function()
		local args = { id = "row", count = 3 }
		terrace(args)
		local built = #map.list("building")
		assert(built == 3, `{built} buildings`)
		t.no_warnings()
		-- Running it again changes nothing, and it can take things away.
		local before = snapshot()
		terrace(args)
		assert(snapshot() == before, `{before} became {snapshot()}`)
		assert(map.delete(map.list("building")[1].id), "nothing deleted")
		assert(#map.list("building") == 2, "the delete took more than one")
		map.shape({ op = "road", id = "r", points = { { 0, 0, -20 }, { 40, 0, -20 } } })
		assert(#map.list("road") > 0, "the road op made no road")
		local escapes = {
			["io.open('/etc/passwd')"] = function()
				return io.open("/etc/passwd")
			end,
			["os.execute('true')"] = function()
				return os.execute("true")
			end,
			["require('x')"] = function()
				return require("x")
			end,
			["map.shape({op = 'script', source = ''})"] = function()
				return map.shape({ op = "script", source = "" })
			end,
		}
		for name, escape in escapes do
			assert(not pcall(escape), `{name} ran`)
		end
	end,

	-- The `city` plugin's schemas and `validate.luau` refuse what the old
	-- typed kinds refused, and reading fills in their defaults.
	plugin_kinds_are_checked_and_filled_in = function()
		local function road(profile, extra)
			local kind = { type = "road", from = "a", to = "b", radius = 30, profile = profile }
			for k, v in extra or {} do
				kind[k] = v
			end
			return kind
		end
		local tri = { { 0, 0 }, { 9, 0 }, { 9, 9 } }
		local outline = { { 0, 0, 0 }, { 9, 0, 0 }, { 9, 0, 9 } }
		local good = {
			road({}),
			{ type = "road_node", control = "roundabout", island_radius = 10 },
			{ type = "building", footprint = tri, interior = {} },
			{ type = "ground", outline = outline, trees = 0 },
			{ type = "stunt", piece = { shape = "corkscrew", width = 6, length = 40, radius = 5, turns = -1 } },
		}
		for i, kind in good do
			local err = plugin.check(kind)
			assert(err == nil, `good kind {i} ({kind.type}) refused: {err}`)
		end
		-- The Rust test's `{"spiral": null}` road has no Luau form: nil leaves
		-- the field out.
		local bad = {
			road({ lane_width = 20 }),
			road({ lanes_forward = 7, lanes_back = 6 }),
			road({ lanes_forward = 0, lanes_back = 0 }),
			road({ props = { spaceship = {} } }),
			road({ unknown = 1 }),
			road({ layers = { { shape = "triangle" } } }),
			road({ layers = { { every_along = { 2, 3 } } } }),
			road({ sweeps = { { height = 0.2, bottom = 0.5 } } }),
			road({}, { radius = 0.1 }),
			road({}, { furniture = { { spacing = 5 } } }),
			road({}, { furniture = { { spacing = 0.1, prefab = "lamp" } } }),
			road({}, { merge = { at = { 0, 0, 0 }, lane = 10, taper = 0 } }),
			{ type = "road", from = "a", to = "b", radius = 30 },
			{ type = "road_node", island_radius = 1 },
			{ type = "road_node", control = "lights" },
			{ type = "building", footprint = { { 0, 0 }, { 9, 0 } } },
			{ type = "building", footprint = tri, facade = { floors = 0 } },
			{ type = "building", footprint = tri, facade = { slots = { attic = {} } } },
			{ type = "building", footprint = tri, interior = { plans = { { rooms = { { 20000, 0 } } } } } },
			{ type = "ground", outline = outline, trees = 1 },
			{ type = "ground", outline = outline, cars = 2 },
			{ type = "stunt", piece = { shape = "loop", width = 6, radius = 0.1 } },
			{ type = "stunt", piece = { shape = "corkscrew", width = 6, length = 40, radius = 5, turns = 0.1 } },
			{ type = "stunt", piece = { shape = "kicker", width = 6 } },
			{ type = "stunt", piece = { shape = "ramp", width = 6 } },
		}
		for i, kind in bad do
			assert(plugin.check(kind) ~= nil, `bad kind {i} ({kind.type}) accepted`)
		end
		map.put({ id = "b", kind = { type = "building", footprint = tri } })
		local building = map.get("b").kind
		assert(building.facade.floors == 4, `floors {building.facade.floors}`)
		assert(type(building.facade.slots) == "table" and next(building.facade.slots) == nil, "slots not empty")
		assert(building.interior == nil, "an interior was filled in")
		map.put({ id = "s", kind = { type = "stunt", piece = { shape = "loop", width = 6, radius = 8 } } })
		local piece = map.get("s").kind.piece
		assert(piece.material == "#c8553d", `material {piece.material}`)
		assert(piece.shift == nil, "a shift was filled in")
	end,
}
