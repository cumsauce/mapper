-- Buildings: pitched roofs and interiors on any footprint, interiors with
-- setbacks, furniture by room use, and the doors, rooms and walks they
-- publish.
local t = require("test/buildings")

-- Builds an L with a pitched roof in its own color, and gives the plan area
-- its roof covers and its highest point.
local function l_roof(shape)
	t.put({
		type = "building",
		footprint = t.L,
		facade = { floors = 2, roof_shape = shape, roof = "#123456", weather = 0 },
	})
	t.no_warnings(shape)
	generated.meshes({ entity = "b" })
	local area, top = 0, 0
	for _, tri in t.triangles("#123456") do
		area += t.plan_area(tri)
		for _, p in tri do
			top = math.max(top, p[2])
		end
	end
	return area, top
end

-- A one-storey 16 by 14 m house whose one room is `rooms[1]`: its wood
-- triangles.
local function furnished(room)
	t.put({
		type = "building",
		footprint = t.HOUSE,
		interior = { furniture = true, plans = { { rooms = { room } } } },
		facade = { floors = 1, shopfront = false },
	})
	t.no_warnings()
	return t.triangles(t.WOOD)
end

-- The bed is the only box 0.55 m high: its top's plan size, short side first.
local function bed_top(boxes)
	local lo, hi = { math.huge, math.huge }, { -math.huge, -math.huge }
	local any = false
	for _, tri in boxes do
		for _, p in tri do
			if math.abs(p[2] - 0.57) < 1e-3 then
				any = true
				lo = { math.min(lo[1], p[1]), math.min(lo[2], p[3]) }
				hi = { math.max(hi[1], p[1]), math.max(hi[2], p[3]) }
			end
		end
	end
	if not any then
		return nil
	end
	local a, b = hi[1] - lo[1], hi[2] - lo[2]
	return { math.min(a, b), math.max(a, b) }
end

-- Upright faces drawn in `material`: their plan segment and the heights
-- they span.
local function upright(material)
	local out = {}
	for _, tri in t.triangles(material) do
		local e = { tri[2][1] - tri[1][1], tri[2][2] - tri[1][2], tri[2][3] - tri[1][3] }
		local f = { tri[3][1] - tri[1][1], tri[3][2] - tri[1][2], tri[3][3] - tri[1][3] }
		local n = {
			e[2] * f[3] - e[3] * f[2],
			e[3] * f[1] - e[1] * f[3],
			e[1] * f[2] - e[2] * f[1],
		}
		local len = math.sqrt(n[1] * n[1] + n[2] * n[2] + n[3] * n[3])
		if not (len < 1e-9 or math.abs(n[2]) > 0.1 * len) then
			-- The two corners farthest apart in plan span the face.
			local p = { { tri[1][1], tri[1][3] }, { tri[2][1], tri[2][3] }, { tri[3][1], tri[3][3] } }
			local best, bi, bj = 0, 1, 2
			for _, ij in { { 1, 2 }, { 2, 3 }, { 1, 3 } } do
				local i, j = ij[1], ij[2]
				local d = math.sqrt((p[i][1] - p[j][1]) ^ 2 + (p[i][2] - p[j][2]) ^ 2)
				if d > best then
					best, bi, bj = d, i, j
				end
			end
			local lo = math.min(tri[1][2], tri[2][2], tri[3][2])
			local hi = math.max(tri[1][2], tri[2][2], tri[3][2])
			table.insert(out, { p[bi], p[bj], lo, hi })
		end
	end
	return out
end

local function off(p, a, b)
	local d = { b[1] - a[1], b[2] - a[2] }
	local l2 = d[1] * d[1] + d[2] * d[2]
	local s = 0
	if l2 > 1e-12 then
		s = math.clamp(((p[1] - a[1]) * d[1] + (p[2] - a[2]) * d[2]) / l2, 0, 1)
	end
	return math.sqrt((p[1] - a[1] - d[1] * s) ^ 2 + (p[2] - a[2] - d[2] * s) ^ 2)
end

-- Every corridor, room and door walk of a building keeps clear of the
-- inside walls at waist height.
local function walks_clear_of_walls(kind)
	t.put(kind)
	t.no_warnings()
	local walls = upright(t.PLASTER)
	assert(#walls > 0, "no inside walls")
	local _, walks = t.game_data()
	local checked = 0
	for _, w in walks do
		if w.kind == "corridor" or w.kind == "room" or w.kind == "door" then
			local a, b = w.a, w.b
			local waist = math.max(a[2], b[2]) + 1
			local n = math.max(math.ceil(math.sqrt((b[1] - a[1]) ^ 2 + (b[3] - a[3]) ^ 2) / 0.1), 1)
			for i = 0, n do
				local s = i / n
				local p = { a[1] + (b[1] - a[1]) * s, a[3] + (b[3] - a[3]) * s }
				for _, wall in walls do
					local c, d, lo, hi = wall[1], wall[2], wall[3], wall[4]
					if lo <= waist and hi >= waist then
						assert(
							off(p, c, d) > 0.08,
							`{t.text(w)} passes ({p[1]}, {p[2]}) by a wall ({c[1]}, {c[2]})-({d[1]}, {d[2]})`
						)
					end
				end
				checked += 1
			end
		end
	end
	assert(checked > 100, `only {checked} points checked`)
end

return {
	hip_and_gable_roofs_cover_an_l = function()
		-- Eaves over a 4 m ground floor and one more, the ridge 2 m above.
		for _, shape in { "hip", "gable" } do
			local area, top = l_roof(shape)
			assert(math.abs(area - 300) < 0.5, `{shape}: roof covers {area} m2`)
			assert(math.abs(top - (4 + 3.2 + 2)) < 1e-3, `{shape}: top at {top}`)
		end
	end,

	a_gable_stands_its_ends_up_as_walls = function()
		t.put({
			type = "building",
			footprint = t.L,
			facade = { floors = 1, roof_shape = "gable", wall = "#654321", weather = 0 },
		})
		-- The two arm ends get a wall triangle peaking 2 m over the eaves.
		local peaks = 0
		for _, tri in t.triangles("#654321") do
			for _, p in tri do
				if math.abs(p[2] - 6) < 1e-3 then
					peaks += 1
				end
			end
		end
		assert(peaks >= 2, `{peaks} wall corners at the peak`)
	end,

	an_l_shaped_building_is_walkable_with_a_stair = function()
		t.put({ type = "building", footprint = t.L, interior = {}, facade = { floors = 3 } })
		t.no_warnings()
		assert(t.has_generated("b#lamp2"), "no lamp on the third floor")
		assert(#t.triangles(t.STEP) > 0, "no stair")
		generated.meshes({ entity = "b" })
		local count, listed = #generated.entities(), #map.list()
		-- The layout written out builds the same, without warnings.
		map.shape({ op = "building_interior", id = "b" })
		local written = map.get("b").kind
		local plans = written.interior and written.interior.plans
		assert(plans and #plans == 3, `{if plans then #plans else 0} plans written`)
		t.no_warnings("written out")
		local again = #generated.entities()
		assert(again == count, `{again} generated, not {count}`)
		assert(#map.list() == listed, "the map gained entities")
	end,

	setbacks_and_an_interior_keep_each_floor_inside_its_walls = function()
		t.put({
			type = "building",
			footprint = t.HOUSE,
			interior = { furniture = true },
			facade = { floors = 4, shopfront = false, setbacks = { { floor = 2, inset = 2 } } },
		})
		t.no_warnings()
		assert(t.has_generated("b#lamp3"), "no lamp on the fourth floor")
		-- Above the third floor's slab, everything inside stands within the
		-- walls stepped 2 m in.
		local third = 4 + 3.2 + 0.1
		local patches = t.patches()
		for _, material in { t.FLOOR, t.PLASTER, t.STEP, t.WOOD } do
			for _, tri in t.triangles(material, patches) do
				for _, p in tri do
					if p[2] > third then
						assert(
							math.abs(p[1]) <= 6 + 1e-3 and math.abs(p[3]) <= 5 + 1e-3,
							`{material} at ({p[1]}, {p[2]}, {p[3]})`
						)
					end
				end
			end
		end
		-- The stair climbs past the step back.
		local climbs = false
		for _, tri in t.triangles(t.STEP, patches) do
			for _, p in tri do
				climbs = climbs or p[2] > third
			end
		end
		assert(climbs, "the stair stops below the step back")
	end,

	a_bedroom_gets_a_bed = function()
		local size = bed_top(furnished({ at = { 8, 7 }, use = "bedroom" }))
		assert(size, "no bed")
		assert(
			math.abs(size[1] - 1.6) < 0.01 and math.abs(size[2] - 2) < 0.01,
			`bed {size[1]} by {size[2]}`
		)
		assert(bed_top(furnished({ at = { 8, 7 }, use = "office" })) == nil, "a bed in an office")
		-- A bare point keeps the choice by size.
		assert(#furnished({ 8, 7 }) > 0, "a bare room point gets no furniture")
	end,

	a_building_with_an_interior_publishes_doors_rooms_and_a_walk_to_the_top = function()
		t.put({
			type = "building",
			footprint = t.HOUSE,
			interior = {},
			address = { street = "Main Street", number = 12 },
			facade = { floors = 3 },
		})
		t.no_warnings()
		generated.meshes({ entity = "b" })
		local buildings, walks, parking = t.game_data()
		assert(#parking == 0, `{#parking} parking places`)
		assert(#buildings == 1, `{#buildings} buildings`)
		local b = buildings[1]
		assert(b.id == "b", `id {b.id}`)
		assert(b.floors == 3, `floors {b.floors}`)
		assert(t.same(b.address, { street = "Main Street", number = 12 }), `address {t.text(b.address)}`)
		assert(#b.footprint == 4, `{#b.footprint} footprint corners`)
		assert(math.abs(b.height - (4 + 2 * 3.2)) < 1e-3, `height {b.height}`)
		-- The front door and a service door at the back or a side.
		local doors = b.doors
		assert(#doors == 2, `doors {t.text(doors)}`)
		assert(doors[1].width > 1, `front door {doors[1].width} wide`)
		assert(doors[2].kind == "service", `second door {doors[2].kind}`)
		local rooms = b.rooms
		for floor = 0, 2 do
			local any = false
			for _, r in rooms do
				any = any or r.floor == floor
			end
			assert(any, `no rooms on floor {floor}`)
		end
		for _, r in rooms do
			assert(r.area > 1, t.text(r))
			assert(#r.outline >= 4, t.text(r))
			assert(type(r.use) == "string", t.text(r))
		end
		-- From the pavement through the door, up the stairs to a room on top.
		local start = t.outside(walks)
		assert(math.abs(start[2]) < 1e-3, `door walk starts at y {start[2]}`)
		assert(t.reaches(walks, start, t.is("stair", 1)), "no stair from floor 1")
		assert(t.reaches(walks, start, t.is("room", 2)), "no room on top reached")
		for _, w in walks do
			assert(w.owner == "b", `walk owned by {w.owner}`)
		end
		-- In at the service door too, and up to the top.
		local service
		local n = 0
		for _, w in walks do
			if w.kind == "door" then
				n += 1
				if n == 2 then
					service = w
					break
				end
			end
		end
		assert(service, "no service door walk")
		assert(t.reaches(walks, service.b, t.is("room", 2)), "the service door leads to no room on top")
	end,

	a_building_without_an_interior_publishes_its_door_and_no_address = function()
		t.put({ type = "building", footprint = { { 0, 0 }, { 12, 0 }, { 12, 8 }, { 0, 8 } }, facade = { floors = 2 } })
		local buildings, walks = t.game_data()
		assert(#buildings == 1, `{#buildings} buildings`)
		assert(buildings[1].address == nil, "an address")
		assert(buildings[1].rooms == nil, "rooms")
		assert(#walks == 1, `{#walks} walks`)
		assert(walks[1].kind == "door", `walk {walks[1].kind}`)
		-- The door is in the longest wall, its outer end 1.5 m out.
		local at, out = buildings[1].doors[1].at, walks[1].b
		local away = math.sqrt((at[1] - out[1]) ^ 2 + (at[3] - out[3]) ^ 2)
		assert(math.abs(away - 1.5) < 1e-2, `door walk ends {away} m out`)
	end,

	interior_walks_never_cut_a_wall = function()
		walks_clear_of_walls({ type = "building", footprint = t.HOUSE, interior = {}, facade = { floors = 3 } })
		walks_clear_of_walls({ type = "building", footprint = t.L, interior = {}, facade = { floors = 3 } })
		walks_clear_of_walls({
			type = "building",
			footprint = t.HOUSE,
			interior = {
				plans = {
					{
						walls = {
							{ from = { 11, 0 }, to = { 11, 7 } },
							{ from = { 11, 7 }, to = { 16, 7 } },
							{ from = { 0, 10 }, to = { 6, 10 }, doors = { 3 } },
						},
						rooms = { { 4, 5 }, { 3, 12 } },
					},
				},
			},
			facade = { floors = 1, shopfront = false },
		})
	end,

	an_l_shaped_room_is_outlined_as_an_l = function()
		-- A wall boxes off the front right corner, leaving the one room an L.
		t.put({
			type = "building",
			footprint = t.HOUSE,
			interior = {
				plans = {
					{
						walls = { { from = { 11, 0 }, to = { 11, 7 } }, { from = { 11, 7 }, to = { 16, 7 } } },
						rooms = { { at = { 4, 10 }, use = "office" } },
					},
				},
			},
			facade = { floors = 1, shopfront = false },
		})
		t.no_warnings()
		local buildings = t.game_data()
		local rooms = buildings[1].rooms
		assert(#rooms == 1, `{#rooms} rooms`)
		local outline = rooms[1].outline
		assert(#outline >= 6, `outline {t.text(outline)}`)
		-- 15.5 by 13.5 inside, less the 5 by 7 corner.
		local area = rooms[1].area
		assert(area > 160 and area < 195, `area {area}`)
		assert(rooms[1].use == "office", `use {rooms[1].use}`)
	end,

	a_service_door_is_asked_for_or_comes_with_an_interior = function()
		local DOOR = "#4a3328"
		local function count(kind)
			t.put(kind)
			t.no_warnings()
			local buildings, walks = t.game_data()
			local door_walks = 0
			for _, w in walks do
				if w.kind == "door" then
					door_walks += 1
				end
			end
			return buildings[1].doors, door_walks, #t.triangles(DOOR)
		end
		local plain = { type = "building", footprint = { { 0, 0 }, { 12, 0 }, { 12, 8 }, { 0, 8 } }, facade = { floors = 2 } }
		local asked = table.clone(plain)
		asked.service_door = true
		local doors, walks, drawn = count(plain)
		assert(#doors == 1 and walks == 1, `{#doors} doors, {walks} door walks`)
		local more, more_walks, more_drawn = count(asked)
		assert(#more == 2 and more_walks == 2, `{#more} doors, {more_walks} door walks`)
		assert(more[2].kind == "service", `second door {more[2].kind}`)
		-- A plain door drawn in the facade, not on the front.
		assert(more_drawn == drawn + 2, `{more_drawn} door triangles, not {drawn} + 2`)
		assert(not t.same(more[2].facing, more[1].facing), "the service door faces the front")
		-- An interior opts out with false.
		t.put({ type = "building", footprint = t.HOUSE, interior = {}, service_door = false, facade = { floors = 2 } })
		local buildings = t.game_data()
		assert(#buildings[1].doors == 1, `{#buildings[1].doors} doors`)
	end,

	interior_floors_wear_along_their_walks = function()
		local function floor_sheets(weather)
			t.put({ type = "building", footprint = t.HOUSE, interior = {}, facade = { floors = 2, weather = weather } })
			t.no_warnings()
			local patches = t.patches()
			local sheets, seen = {}, {}
			for _, e in patches do
				local m = e.kind.material
				if m and string.sub(m, 1, 8) == "surface:" and not seen[m] then
					local sheet = t.decode(string.sub(m, 9))
					if sheet.materials and sheet.materials[1] == t.FLOOR then
						seen[m] = true
						table.insert(sheets, sheet)
					end
				end
			end
			return sheets, #t.triangles(t.FLOOR, patches)
		end
		-- A floor sheet a storey, each worn along its corridor and doorways.
		local sheets = floor_sheets(0.5)
		assert(#sheets == 2, `{#sheets} floor sheets`)
		for _, sheet in sheets do
			local paths = sheet.recipe.paths
			assert(#paths >= 3 and #paths <= 32, `{#paths} wear paths`)
			-- The floor stays plain; its paths are as worn as the weather.
			assert((sheet.recipe.age or 0) == 0, `floor age {sheet.recipe.age}`)
			local grime = paths[1].grime
			assert(math.abs(grime - 2 * 0.5 * 0.3) < 1e-6, `grime {grime}`)
		end
		-- New, the floor is its plain colour.
		local new, plain = floor_sheets(0)
		assert(#new == 0, `{#new} floor sheets when new`)
		assert(plain > 0, "no plain floor")
	end,
	a_wall_the_ground_rises_against_is_blind_under_it = function()
		-- The ground stands 3 m over the floor along the back (z = 12).
		t.put({
			type = "building",
			footprint = { { 0, 0 }, { 24, 0 }, { 24, 12 }, { 0, 12 } },
			facade = { floors = 3, glass = "#102030", weather = 0 },
			grade = { 0, 0, 3, 3 },
		})
		t.no_warnings("graded")
		local front, buried = 0, 0
		for _, tri in t.triangles("#102030") do
			for _, p in tri do
				if p[3] < 0.5 and p[2] < 1 then
					front += 1
				elseif p[3] > 11.5 and p[2] < 2.95 then
					buried += 1
				end
			end
		end
		assert(front > 0, "no shopfront glass along the front")
		assert(buried == 0, `{buried} glass corners under the ground at the back`)
	end,
}
