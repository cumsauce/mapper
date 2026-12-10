-- Garages: ramp layouts that climb from the entry to the roof, the bays and
-- walks they publish, stair cores, and warnings when a layout does not fit.
local t = require("test/buildings")

local WIDE = { { 0, 0 }, { 40, 0 }, { 40, 30 }, { 0, 30 } }
local NARROW = { { 0, 0 }, { 40, 0 }, { 40, 16 }, { 0, 16 } }
local BIG = { { 0, 0 }, { 60, 0 }, { 60, 40 }, { 0, 40 } }
local SMALL = { { 0, 0 }, { 12, 0 }, { 12, 10 }, { 0, 10 } }

local function garage(footprint, ramps, floors, core)
	return {
		type = "building",
		footprint = footprint,
		garage = { ramps = ramps, stair_core = core },
		facade = { floors = floors or 3 },
	}
end

-- A three-level garage on `footprint` with ramps laid out as `ramps`: no
-- warnings, decks at `decks`, and a route in at the entry, at `from`, up the
-- ramps and out onto the roof at `to`.
local function garage_climbs(footprint, ramps, decks, from, to)
	t.put(garage(footprint, ramps))
	t.no_warnings(ramps)
	local meshes = generated.meshes()
	for _, y in decks do
		local found = false
		for _, m in meshes do
			for _, p in m.positions do
				if math.abs(p[2] - y) < 1e-3 then
					found = true
					break
				end
			end
			if found then
				break
			end
		end
		assert(found, `{ramps}: no deck at {y}`)
	end
	local check = map.route({ from = from, to = to, cell = 0.25 })
	assert(check.computed_reachable, `{ramps}: {check.message}`)
end

-- A three-level garage's game data: bays on every one of its `decks` and a
-- walk from the entry up the ramps onto the roof deck, and a stair core
-- joining each storey to the next. Gives the building.
local function garage_data(footprint, ramps, decks)
	t.put(garage(footprint, ramps))
	t.no_warnings(ramps)
	local buildings, walks, parking = t.game_data()
	assert(#buildings == 1, `{ramps}: {#buildings} buildings`)
	local b = buildings[1]
	assert(b.use == "garage", `{ramps}: use {b.use}`)
	assert(b.garage.levels == decks, `{ramps}: {b.garage.levels} levels`)
	assert(b.garage.bays == #parking, `{ramps}: {b.garage.bays} bays, {#parking} published`)
	assert(b.doors[1].kind == "garage", `{ramps}: first door {b.doors[1].kind}`)
	for level = 0, decks - 1 do
		local any = false
		for _, p in parking do
			any = any or (p.level == level and p.kind == "garage")
		end
		assert(any, `{ramps}: no bays on deck {level}`)
	end
	for _, p in parking do
		assert(type(p.access) == "table", `{ramps}: a bay without access`)
	end
	local start = t.outside(walks)
	assert(t.reaches(walks, start, t.is("ramp")), `{ramps}: no ramp from the entry`)
	assert(t.reaches(walks, start, t.is("deck", decks - 1)), `{ramps}: the roof deck cannot be walked to`)
	-- A stair core: a door from the street, and flights joining every deck
	-- to the next, up to the roof.
	local service = false
	for _, d in b.doors do
		service = service or d.kind == "service"
	end
	assert(service, `{ramps}: no stair core door`)
	local core
	for _, w in walks do
		if w.kind == "door" and math.abs(w.width - 1.2) < 1e-3 then
			core = w
			break
		end
	end
	assert(core, `{ramps}: no stair core door walk`)
	-- Storeys are every deck, or every other in a split level.
	for storey = 0, 2 do
		local level = storey * (decks - 1) // 3
		assert(t.reaches(walks, core.b, t.is("stair", level)), `{ramps}: no stair from deck {level}`)
	end
	local top = 9
	local roof = false
	for _, w in walks do
		roof = roof or (w.kind == "stair" and math.abs(w.b[2] - top) < 1e-2)
	end
	assert(roof, `{ramps}: the stair does not reach the roof deck`)
	return b
end

return {
	a_garage_climbs_by_ramps_from_its_entry_to_its_roof = function()
		-- In at the entry in the middle of a long side (z = 30, the last of
		-- the longest), up the ramps and out onto the middle of the roof.
		for _, ramps in { "straight", "switchback", "helix", "auto" } do
			garage_climbs(WIDE, ramps, { 0.02, 3, 6, 9 }, { 20, 0.1, 28 }, { 20, 9.1, 15 })
		end
	end,

	a_split_level_garage_climbs_half_a_storey_at_a_time = function()
		-- The front half (z near 40) at 0, 3, 6 and 9; the back half between.
		garage_climbs(BIG, "split", { 0.02, 1.5, 3, 4.5, 6, 7.5, 9 }, { 30, 0.1, 38 }, { 30, 9.1, 33 })
	end,

	a_helix_outside_a_narrow_garage_still_climbs = function()
		-- 40 by 16: no corner holds the tower, so it stands against an end.
		garage_climbs(NARROW, "helix", { 0.02, 3, 6, 9 }, { 20, 0.1, 14 }, { 20, 9.1, 8 })
	end,

	a_garage_too_small_for_a_ramp_is_warned_about = function()
		t.put({ type = "building", footprint = SMALL, garage = {}, facade = { floors = 3 } })
		local warnings = generated.warnings()
		assert(t.warned(warnings, nil, "no room for a"), t.show(warnings))
	end,

	a_ramp_layout_that_does_not_fit_is_warned_about = function()
		for _, case in {
			{ WIDE, "split", "split level" },
			{ SMALL, "switchback", "switchback" },
			{ SMALL, "auto", "any ramp layout" },
		} do
			t.put(garage(case[1], case[2]))
			local warnings = generated.warnings()
			assert(t.warned(warnings, nil, case[3]), `{case[2]}: {t.show(warnings)}`)
		end
	end,

	a_garage_publishes_bays_and_a_walk_up_every_ramp_layout = function()
		for _, ramps in { "straight", "switchback", "helix" } do
			local b = garage_data(WIDE, ramps, 4)
			assert(b.garage.tower == nil, `{ramps}: a tower`)
		end
		garage_data(BIG, "split", 7)
		-- The helix outside a narrow garage gives its tower's outline.
		local b = garage_data(NARROW, "helix", 4)
		assert(b.garage.tower and #b.garage.tower == 4, `tower {t.text(b.garage.tower)}`)
	end,

	a_helix_tower_over_a_neighbour_is_warned_about = function()
		t.put(garage(NARROW, "helix"))
		-- A house against each end: the tower stands on one of them.
		for _, house in { { "west", -10 }, { "east", 42 } } do
			local x = house[2]
			t.put({
				type = "building",
				footprint = { { x, 4 }, { x + 8, 4 }, { x + 8, 12 }, { x, 12 } },
				facade = { floors = 1 },
			}, house[1])
		end
		local warnings = generated.warnings()
		assert(t.warned(warnings, "b:", "helix tower", "overlaps"), t.show(warnings))
	end,

	a_helix_tower_over_a_road_or_off_its_ground_is_warned_about = function()
		-- Roads past both ends: the tower stands on one of them.
		map.shape({ op = "road", id = "west", points = { { -8, 0, -30 }, { -8, 0, 50 } } })
		map.shape({ op = "road", id = "east", points = { { 48, 0, -30 }, { 48, 0, 50 } } })
		t.put(garage(NARROW, "helix"))
		t.put({ type = "ground", outline = { { -1, 0, -1 }, { 41, 0, -1 }, { 41, 0, 17 }, { -1, 0, 17 } } }, "lot")
		local warnings = generated.warnings()
		assert(t.warned(warnings, "b:", "overlaps road"), t.show(warnings))
		assert(t.warned(warnings, "b:", "partly off its ground lot"), t.show(warnings))
	end,

	a_split_level_stair_reaches_the_back_half_decks = function()
		t.put(garage(BIG, "split"))
		t.no_warnings()
		local _, walks = t.game_data()
		-- Without the ramps, only stairs lead from the ground to the back
		-- half's decks (levels 1, 3 and 5, half a storey up).
		local on_foot = t.on_foot(walks)
		local start = t.outside(on_foot)
		for _, level in { 1, 3, 5 } do
			assert(t.reaches(on_foot, start, t.is("deck", level)), `the back half-deck {level} cannot be climbed to`)
		end
		assert(t.reaches(on_foot, start, t.is("deck", 6)), "the roof deck cannot be climbed to")
	end,

	a_garage_with_no_room_for_a_stair_core_is_warned_about = function()
		-- Five meters deep: no 6 m core fits anywhere.
		t.put({ type = "building", footprint = { { 0, 0 }, { 40, 0 }, { 40, 5 }, { 0, 5 } }, garage = {}, facade = { floors = 2 } })
		local warnings = generated.warnings()
		assert(t.warned(warnings, nil, "no room for a stair core: people walk the ramps"), t.show(warnings))
	end,

	a_helix_tower_under_the_bulge_of_a_curved_road_is_warned_about = function()
		-- Where the tower stands, from the garage alone.
		t.put(garage(NARROW, "helix"))
		local buildings = t.game_data()
		local tower = buildings[1].garage.tower
		assert(tower, "no tower")
		local x0, x1, z1 = math.huge, -math.huge, -math.huge
		for _, p in tower do
			x0, x1, z1 = math.min(x0, p[1]), math.max(x1, p[1]), math.max(z1, p[2])
		end
		map.delete("b")
		-- A road turning a right angle 8 m clear of the tower's outer top
		-- corner each way: its straights miss the tower, the 40 m curve
		-- between them cuts across it.
		local east = x0 > 20
		local cx, sx = if east then x1 + 8 else x0 - 8, if east then 1 else -1
		local cz = z1 + 8
		map.shape({
			op = "road",
			id = "bend",
			radius = 40,
			points = { { cx, 0, cz - 90 }, { cx, 0, cz }, { cx - sx * 90, 0, cz } },
		})
		t.put(garage(NARROW, "helix"))
		local warnings = generated.warnings()
		assert(t.warned(warnings, "b:", "overlaps road"), t.show(warnings))
	end,

	every_stair_core_is_walked_into_from_outside = function()
		-- Slanted sides: a core at the back or by a side has no face on the
		-- outline, so it is walked to across the ground deck.
		local slanted = { { 0, 0 }, { 44, 0 }, { 38, 32 }, { 6, 32 } }
		for _, case in {
			{ WIDE, "straight", "auto" },
			{ WIDE, "switchback", "auto" },
			{ WIDE, "helix", "auto" },
			{ NARROW, "helix", "auto" },
			{ BIG, "split", "auto" },
			{ WIDE, "straight", "back" },
			{ WIDE, "straight", "side" },
			{ WIDE, "switchback", "back" },
			{ WIDE, "switchback", "side" },
			{ WIDE, "helix", "back" },
			{ WIDE, "helix", "side" },
			{ slanted, "straight", "back" },
			{ slanted, "straight", "side" },
			{ slanted, "switchback", "back" },
			{ slanted, "switchback", "side" },
			{ slanted, "helix", "back" },
			{ slanted, "helix", "side" },
		} do
			local ring, ramps, core = case[1], case[2], case[3]
			local what = `{ramps} {core}`
			t.put(garage(ring, ramps, 3, core))
			t.no_warnings(what)
			local buildings, walks = t.game_data()
			local top = buildings[1].garage.levels - 1
			local on_foot = t.on_foot(walks)
			-- People's doors, not the vehicle entry, ending outside.
			local starts = {}
			for _, w in on_foot do
				if w.kind == "door" and math.abs(w.width - 1.2) < 1e-3 and not t.inside_ring({ w.b[1], w.b[3] }, ring) then
					table.insert(starts, w.b)
				end
			end
			assert(#starts > 0, `{what}: no door from outside`)
			local roof = false
			for _, s in starts do
				assert(t.reaches(on_foot, s, t.is("stair")), `{what}: a door at ({s[1]}, {s[2]}, {s[3]}) leads to no stair`)
				roof = roof or t.reaches(on_foot, s, t.is("deck", top))
			end
			assert(roof, `{what}: the roof deck is not climbed to without ramps`)
		end
	end,
}
