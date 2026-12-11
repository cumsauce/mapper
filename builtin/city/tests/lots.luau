-- What `city_fill` lays out in a block: parking bays and walks the ground
-- generator publishes, addresses, and the suburb's streets joining the
-- outer roads.
local places = require("test/places")

-- The plan point `[x, z]` of a point `[x, y, z]`.
local function plan(p)
	return { p[1], p[3] }
end

-- A house and its driveway on a lot as wide as `width`, over many draws.
local function house_beside_drive(width)
	local house = require("lot/house")
	local function rect(x0, x1, y0, y1)
		return { { x0, y0 }, { x1, y0 }, { x1, y1 }, { x0, y1 } }
	end
	local function range(a, b)
		return a + (b - a) * math.random()
	end
	local function pick(list)
		return list[math.random(#list)]
	end
	for seed = 1, 200 do
		math.randomseed(seed)
		local lot = { width = width, depth = 30 }
		local plan = house.plan(lot, function(x, y) return { x, y } end, rect, 5, 2, range, pick, 0)
		if plan.garage == nil then
			local drive_from = plan.drive[1][1]
			local house_to = plan.footprint[2][1]
			assert(drive_from >= house_to + 0.25, `seed {seed}: a {width} m lot has its drive from {drive_from} inside a house to {house_to}`)
		end
	end
end

return {
	a_drive_never_runs_through_a_house_on_a_narrow_lot = function()
		for _, width in { 7, 8, 9, 10, 12, 16 } do
			house_beside_drive(width)
		end
	end,

	a_parking_lot_publishes_its_bays_with_an_aisle_behind_each = function()
		places.block(28)
		places.fill("parking")
		local bays = {}
		for _, b in generated.data("parking") or {} do
			if b.kind == "lot" then
				table.insert(bays, b)
			end
		end
		assert(#bays >= 8, `{#bays} bays`)
		for i, bay in bays do
			assert(math.abs(bay.size[1] - 2.6) < 1e-4, `bay {i} width {bay.size[1]}`)
			assert(math.abs(bay.size[2] - 5) < 1e-4, `bay {i} length {bay.size[2]}`)
			assert(string.sub(bay.owner, 1, 2) == "d-", `bay {i} owner {bay.owner}`)
			local heading = math.rad(bay.heading)
			local back = { bay.access[1] - bay.at[1], bay.access[3] - bay.at[3] }
			local gap = math.sqrt(back[1] ^ 2 + back[2] ^ 2)
			assert(gap >= 2.3 and gap < 5.7, `bay {i} aisle {gap} m away`)
			-- The car drives in nose first: the aisle lies behind it.
			local ahead = back[1] * math.sin(heading) + back[2] * math.cos(heading)
			assert(ahead < -2, `bay {i} aisle {ahead} m ahead`)
		end
	end,

	plaza_walks_reach_the_block_edge_and_wear_the_paving = function()
		places.block(50)
		places.fill("plaza")
		local ground
		for _, e in map.list("ground") do
			if e.group == "d" and e.kind.surface == "plaza" then
				ground = e
			end
		end
		assert(ground, "no plaza")
		local edge = {}
		for i, p in ground.kind.outline do
			edge[i] = p
		end
		edge[#edge + 1] = ground.kind.outline[1]
		local segments, outer, ends = 0, 0, {}
		for _, w in generated.data("walks") or {} do
			if w.owner == ground.id and w.kind == "plaza" then
				segments += 1
				table.insert(ends, w.a)
				table.insert(ends, w.b)
			end
		end
		local joined = 0
		for i, p in ends do
			if geo.nearest(edge, { p[1], p[3] }) < 0.5 then
				outer += 1
			end
			for j, q in ends do
				if i ~= j and math.abs(p[1] - q[1]) < 0.05 and math.abs(p[3] - q[3]) < 0.05 then
					joined += 1
					break
				end
			end
		end
		assert(segments >= 6, `{segments} walk segments`)
		-- At least two entrances on the block's edge, where the sidewalk is.
		assert(outer >= 2, `{outer} entrances`)
		-- Everything but the entrances and the benches' ends meets another walk.
		assert(joined * 2 >= #ends, `{joined} of {#ends} ends joined`)
		local worn = false
		for _, m in generated.meshes({ entity = ground.id }) do
			if m.entity == ground.id and m.material and string.find(m.material, '"paths":[{', 1, true) then
				worn = true
			end
		end
		assert(worn, "no trodden paths on the plaza")
	end,

	city_fill_gives_each_building_an_address_on_its_street = function()
		places.block(50)
		places.fill("midtown")
		local by_street, count, streets = {}, 0, 0
		for _, e in map.list("building") do
			if e.group == "d" then
				count += 1
				local x, z = 0, 0
				local n = #e.kind.footprint
				for _, p in e.kind.footprint do
					x += p[1] / n
					z += p[2] / n
				end
				local street, number = e.kind.address.street, e.kind.address.number
				assert(number > 0, `{e.id}: number {number}`)
				-- Pieces of a split road are one street, named after the road.
				assert(
					street == "x-50" or street == "x50" or street == "z-50" or street == "z50",
					`{e.id}: street {street}`
				)
				local along = if string.sub(street, 1, 1) == "x" then x else z
				if not by_street[street] then
					by_street[street] = {}
					streets += 1
				end
				table.insert(by_street[street], { along, number })
			end
		end
		assert(count >= 8, `{count} buildings`)
		assert(streets >= 3, `{streets} streets`)
		for street, houses in by_street do
			-- One block faces one side of each street: one parity, rising
			-- along the road, never repeated.
			table.sort(houses, function(a, b)
				return a[1] < b[1]
			end)
			local parity = houses[1][2] % 2
			for i = 2, #houses do
				assert(houses[i][2] > houses[i - 1][2], `{street}: {houses[i - 1][2]} then {houses[i][2]}`)
			end
			for _, h in houses do
				assert(h[2] % 2 == parity, `{street}: {h[2]} breaks the parity`)
			end
		end
	end,

	a_suburb_refill_leaves_no_junction_of_two_roads = function()
		places.block(80)
		local before = {}
		for _, e in map.list("road") do
			table.insert(before, e.id)
		end
		table.sort(before)
		places.fill("suburb")
		-- Roads and nodes outside the fill, and nodes of degree two.
		local first = places.census()
		assert(first.streets >= 1, `{first.streets} streets`)
		assert(first.two == 0, `{first.two} nodes of two roads`)
		-- Filling again replaces the fill.
		places.fill("suburb")
		local again = places.census()
		assert(again.two == 0, `refilled: {again.two} nodes of two roads`)
		assert(places.same(again.outside, first.outside), "refilled: the outer roads changed")
		assert(again.streets == first.streets, `refilled: {again.streets} streets, not {first.streets}`)
		places.evaluates()
		-- Clearing the fill joins the outer roads back as they were.
		require("lot/clear")("d")
		local cleared = places.census()
		assert(
			places.same(cleared.outside, before),
			`cleared: roads {table.concat(cleared.outside, " ")}, not {table.concat(before, " ")}`
		)
		assert(cleared.two == 0, `cleared: {cleared.two} nodes of two roads`)
		assert(cleared.streets == 0, `cleared: {cleared.streets} streets`)
	end,

	a_car_parks_entry_and_the_sidewalks_meet_the_lots_aisles = function()
		places.block(50)
		places.fill("parking")
		local function gap(p, a, b)
			return places.to_segment(plan(p), plan(a), plan(b))
		end
		local walks = generated.data("walks") or {}
		local aisles, sidewalks, doors = {}, {}, {}
		local garages = {}
		for _, e in map.list("building") do
			if e.group == "d" and e.kind.garage ~= nil then
				garages[e.id] = true
			end
		end
		for _, w in walks do
			if w.kind == "aisle" then
				table.insert(aisles, w)
			end
			if w.kind == "sidewalk" then
				table.insert(sidewalks, w)
			end
			if w.kind == "door" and garages[w.owner] then
				table.insert(doors, w)
			end
		end
		local worst = 0
		for _, door in doors do
			local near = math.huge
			for _, a in aisles do
				near = math.min(near, gap(door.b, a.a, a.b))
			end
			worst = math.max(worst, near)
		end
		local linked = 0
		for _, a in aisles do
			for _, p in { a.a, a.b } do
				local near = math.huge
				for _, s in sidewalks do
					near = math.min(near, gap(p, s.a, s.b))
				end
				if near < 3 then
					linked += 1
				end
			end
		end
		assert(#aisles >= 3, `{#aisles} aisles`)
		assert(#sidewalks >= 1, `{#sidewalks} sidewalks`)
		assert(#doors >= 1, `{#doors} car park doors`)
		assert(worst < 3, `a car park door is {worst} m from an aisle`)
		assert(linked >= 2, `{linked} aisle ends meet a sidewalk`)
	end,

	a_plugin_hook_rejoins_the_outer_road_when_a_suburb_group_is_deleted = function()
		places.block(80)
		local before = places.census()
		places.fill("suburb")
		local filled = places.census()
		assert(filled.streets >= 1, `{filled.streets} streets`)
		assert(not places.same(filled.outside, before.outside), "the fill split no outer road")
		map.shape({ op = "delete", group = "d" })
		local after = places.census()
		assert(after.two == 0, `{after.two} nodes of two roads`)
		assert(after.streets == 0, `{after.streets} streets`)
		assert(
			places.same(after.outside, before.outside),
			`roads {table.concat(after.outside, " ")}, not {table.concat(before.outside, " ")}`
		)
		places.evaluates()
	end,

	refilling_a_suburb_rejoins_halves_that_differ_only_in_radius = function()
		places.block(80)
		places.fill("suburb")
		-- One half of each road a cul-de-sac split is given another radius:
		-- the halves are straight, so it changes nothing they build.
		local edit = require("ops/edit")
		local edited = 0
		for _, n in map.list("road_node") do
			if string.sub(n.id, 1, 5) == "d-cul" then
				for _, leg in edit.legs(n.id) do
					if leg.entity.group ~= "d" and edited < 1 then
						map.shape({ op = "road_edit", id = leg.entity.id, radius = 60 })
						edited += 1
					end
				end
			end
		end
		assert(edited == 1, `{edited} outer roads edited`)
		-- Filling again as houses clears the suburb and joins the road back.
		places.fill("houses")
		local after = places.census()
		assert(after.two == 0, `{after.two} nodes of two roads`)
		assert(after.streets == 0, `{after.streets} streets`)
		for _, n in map.list("road_node") do
			assert(string.sub(n.id, 1, 5) ~= "d-cul", `\`{n.id}\` is left`)
		end
		places.evaluates()
	end,
	an_item_stands_on_a_flat_ground_that_tilts_across_its_middle = function()
		-- Corners at different heights: the middle lies off every edge's
		-- height, and items there stood at the nearest edge's, buried.
		map.put({
			id = "tilt",
			name = "tilt",
			transform = { translation = { 0, 0, 0 }, rotation = { 0, 0, 0 }, scale = { 1, 1, 1 } },
			kind = {
				type = "ground",
				surface = "plaza",
				outline = { { -40, 0, -40 }, { 40, 4, -40 }, { 40, 16, 40 }, { -40, 4, 40 } },
				items = { { kind = "lamp", at = { 5, 5 } } },
				props = { lamp = { asset = "x/lamp.gltf" } },
			},
		})
		local found = nil
		for _, e in generated.entities("linked_prop") do
			found = e
		end
		assert(found, "no lamp")
		local y = found.transform.translation[2]
		local surface = require("test/common").drawn_top("tilt#", 5, 5)
		assert(surface and math.abs(y - surface) < 0.1, `the lamp stands at {y}, the surface at {surface}`)
		-- Between the corners' heights, not at the nearest edge's (10.75).
		assert(y > 4 and y < 10, `the lamp stands at {y}`)
	end,
	items_on_a_slope_stand_on_pads_or_their_lowest_ground = function()
		-- Paving climbing 8% east: a fountain stands on a level pad, a bench
		-- (its legs east and west) on the lower leg's ground.
		map.put({
			id = "tilt",
			name = "tilt",
			transform = { translation = { 0, 0, 0 }, rotation = { 0, 0, 0 }, scale = { 1, 1, 1 } },
			kind = {
				type = "ground",
				surface = "plaza",
				outline = { { -30, 0, -30 }, { 30, 4.8, -30 }, { 30, 4.8, 30 }, { -30, 0, 30 } },
				items = {
					{ kind = "fountain", at = { 0, 0 }, size = 3 },
					{ kind = "bench", at = { -15, 10 }, facing = 0 },
				},
			},
		})
		local ITEMS = { ["#b5ada0"] = true, ["#8f877b"] = true, ["#2f3336"] = true, ["#7a5a3c"] = true, ["#3f6f80"] = true }
		local paving = {}
		local rim, pad, bench, west = math.huge, math.huge, math.huge, math.huge
		for _, e in generated.entities("mesh_patch") do
			if string.sub(e.id, 1, 5) ~= "tilt#" then
				continue
			end
			local m = e.kind.material
			if not ITEMS[m] then
				paving[#paving + 1] = e
				continue
			end
			for _, p in e.kind.vertices do
				local q = geo.transform(p, e.transform)
				local near = math.abs(q[1]) < 4.5 and math.abs(q[3]) < 4.5
				if m == "#b5ada0" and near then
					rim = math.min(rim, q[2])
				elseif m == "#8f877b" and near then
					pad = math.min(pad, q[2])
				elseif m == "#2f3336" and math.abs(q[3] - 10) < 1 then
					bench = math.min(bench, q[2])
					west = math.min(west, q[1])
				end
			end
		end
		-- The paving's drawn height at a plan point.
		local function ground(x, z)
			for _, e in paving do
				local vs, ix = e.kind.vertices, e.kind.indices
				for i = 1, #ix, 3 do
					local a, b, c = vs[ix[i] + 1], vs[ix[i + 1] + 1], vs[ix[i + 2] + 1]
					local det = (b[3] - c[3]) * (a[1] - c[1]) + (c[1] - b[1]) * (a[3] - c[3])
					if math.abs(det) > 1e-9 then
						local u = ((b[3] - c[3]) * (x - c[1]) + (c[1] - b[1]) * (z - c[3])) / det
						local w = ((c[3] - a[3]) * (x - c[1]) + (a[1] - c[1]) * (z - c[3])) / det
						if u >= -1e-4 and w >= -1e-4 and 1 - u - w >= -1e-4 then
							return u * a[2] + w * b[2] + (1 - u - w) * c[2]
						end
					end
				end
			end
			error(`no paving at {x}, {z}`)
		end
		-- The rim stands clear of the highest ground under it (3.2 m east),
		-- and the pad reaches the lowest (3.6 m west).
		local high, low = math.max(ground(3.2, 0), ground(3.2, 3.2)), ground(-3.6, 0)
		assert(rim >= high - 0.01, `the fountain's rim at {rim} is buried under {high}`)
		assert(pad <= low, `the pad stops at {pad}, over the ground at {low}`)
		local leg = ground(west, 10)
		assert(math.abs(bench - leg) < 0.03, `the bench's foot at {bench}, its lower leg's ground at {leg}`)
	end,
	a_walk_too_steep_to_walk_climbs_in_steps = function()
		-- Gravel climbing 10 m over 20 m north, and a gentle one beside it.
		local function slope(id, x, rise)
			map.put({
				id = id,
				name = id,
				transform = { translation = { x, 0, 0 }, rotation = { 0, 0, 0 }, scale = { 1, 1, 1 } },
				kind = {
					type = "ground",
					surface = "gravel",
					outline = { { -2, 0, -10 }, { 2, 0, -10 }, { 2, rise, 10 }, { -2, rise, 10 } },
					walks = { { points = { { 0, -10 }, { 0, 10 } }, width = 2.4, kind = "path" } },
				},
			})
		end
		slope("steep", 0, 10)
		slope("gentle", 20, 1.6)
		local function treads(prefix)
			local tops = {}
			for _, e in generated.entities("mesh_patch") do
				if string.sub(e.id, 1, #prefix) ~= prefix or e.kind.material ~= "#a8a296" then
					continue
				end
				local vs, ix = e.kind.vertices, e.kind.indices
				for i = 1, #ix, 3 do
					local a, b, c = vs[ix[i] + 1], vs[ix[i + 1] + 1], vs[ix[i + 2] + 1]
					if math.abs(a[2] - b[2]) < 1e-4 and math.abs(a[2] - c[2]) < 1e-4 then
						local z = (a[3] + b[3] + c[3]) / 3
						tops[#tops + 1] = { z = z, y = a[2] }
					end
				end
			end
			table.sort(tops, function(p, q)
				return p.z < q.z
			end)
			return tops
		end
		assert(#treads("gentle#") == 0, "an 8% walk is stepped")
		local tops = treads("steep#")
		assert(#tops > 40, `{#tops} tread triangles on a 50% climb`)
		-- Every tread is clear of the slope (y = 0.5 (z + 10)) under
		-- it, and no riser is a scramble.
		local worst = 0
		for i, t in tops do
			assert(t.y >= 0.5 * (t.z + 10), `a tread at z {t.z} lies at {t.y}, in the slope`)
			if i > 1 and t.y - tops[i - 1].y > 0.2 then error(`riser at z {t.z}: {tops[i-1].y} -> {t.y}, ground {g}, first {tops[1].z} {tops[1].y} last {tops[#tops].z} {tops[#tops].y}`) end
			if i > 1 then
				worst = math.max(worst, t.y - tops[i - 1].y)
			end
		end
		assert(worst <= 0.25, `a riser {worst} m high`)
	end,
	a_flight_up_a_steep_bank_is_built_out_from_its_foot = function()
		-- A terrain rising 6.4 m to a ridge at z = 14, at up to 120%, and
		-- draped gravel with a path straight up it.
		map.shape({ op = "terrain_create", id = "land", center = { 0, 0, 0 }, size = { 80, 80 }, spacing = 2 })
		-- A ridge along z = 14: raised the same all along it.
		for x = -36, 36, 2 do
			map.shape({ op = "terrain_sculpt", id = "land", mode = "raise", at = { x, 14 }, radius = 8, amount = 1.6 })
		end
		map.put({
			id = "bank",
			name = "bank",
			transform = { translation = { 0, 0, 0 }, rotation = { 0, 0, 0 }, scale = { 1, 1, 1 } },
			kind = {
				type = "ground",
				surface = "gravel",
				drape = true,
				outline = { { -10, 0, -20 }, { 10, 0, -20 }, { 10, 0, 22 }, { -10, 0, 22 } },
				walks = { { points = { { 0, -20 }, { 0, 14 } }, width = 2.4, kind = "path" } },
			},
		})
		local tops, gravel = {}, {}
		for _, e in generated.entities("mesh_patch") do
			if string.sub(e.id, 1, 5) ~= "bank#" then
				continue
			end
			local vs, ix = e.kind.vertices, e.kind.indices
			for i = 1, #ix, 3 do
				local a, b, c = vs[ix[i] + 1], vs[ix[i + 1] + 1], vs[ix[i + 2] + 1]
				if e.kind.material ~= "#a8a296" then
					gravel[#gravel + 1] = { a, b, c }
				elseif math.abs(a[2] - b[2]) < 1e-4 and math.abs(a[2] - c[2]) < 1e-4 then
					tops[#tops + 1] = { z = (a[3] + b[3] + c[3]) / 3, y = a[2] }
				end
			end
		end
		local function ground(x, z)
			for _, t in gravel do
				local a, b, c = t[1], t[2], t[3]
				local det = (b[3] - c[3]) * (a[1] - c[1]) + (c[1] - b[1]) * (a[3] - c[3])
				if math.abs(det) > 1e-9 then
					local u = ((b[3] - c[3]) * (x - c[1]) + (c[1] - b[1]) * (z - c[3])) / det
					local w = ((c[3] - a[3]) * (x - c[1]) + (a[1] - c[1]) * (z - c[3])) / det
					if u >= -1e-4 and w >= -1e-4 and 1 - u - w >= -1e-4 then
						return u * a[2] + w * b[2] + (1 - u - w) * c[2]
					end
				end
			end
			return -math.huge
		end
		table.sort(tops, function(p, q)
			return p.z < q.z
		end)
		assert(#tops > 0, "the bank has no steps")
		-- It reaches out past the bank's foot (z 6) onto the level.
		assert(tops[1].z < 5, `the flight starts at z {tops[1].z}`)
		local worst = 0
		for i, t in tops do
			local g = ground(0, t.z)
			assert(t.y >= g - 1e-3, `a tread at z {t.z} lies at {t.y}, under the ground at {g}`)
			if i > 1 then
				worst = math.max(worst, t.y - tops[i - 1].y)
			end
		end
		assert(worst <= 0.2, `a riser {worst} m high`)
	end,
}
