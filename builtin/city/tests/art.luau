-- The generic art (lib/art, drawn from boxes) dresses the city: plant on flat
-- roofs, fittings on walls, and things in yards and behind buildings.
local places = require("test/places")

-- How many placements carry each mark in their IDs (`d-3#r1/all#0` is
-- one patch of the placement `d-3#r1`).
local function marks()
	local found = {}
	for _, e in generated.entities("mesh_patch") do
		found[string.match(e.id, "^[^/]*")] = true
	end
	local count = {}
	for id in found do
		local mark = string.match(id, "#(%a+)")
		if mark then
			count[mark] = (count[mark] or 0) + 1
		end
	end
	return count
end

return {
	midtown_roofs_and_walls_carry_art = function()
		places.block(50)
		places.fill("midtown")
		local n = marks()
		assert((n.r or 0) >= 3, `{n.r} pieces of roof plant`)
		local walls = (n.fb or 0) + (n.fa or 0)
		assert(walls >= 2, `{walls} balconies and window units`)
	end,

	a_building_slot_replaces_the_roof_plant = function()
		map.put({
			id = "tall",
			name = "tall",
			transform = { translation = { 0, 0, 0 }, rotation = { 0, 0, 0 }, scale = { 1, 1, 1 } },
			kind = {
				type = "building",
				footprint = { { 0, 0 }, { 24, 0 }, { 24, 18 }, { 0, 18 } },
				facade = { floors = 6, clutter = true, slots = { roof = { prefab = "nothing" } } },
			},
		})
		assert(marks().r == nil, "roof plant under a roof slot")
	end,

	building_art_is_reported_as_placeholder = function()
		local function warned(facade)
			map.put({
				id = "tall",
				name = "tall",
				transform = { translation = { 0, 0, 0 }, rotation = { 0, 0, 0 }, scale = { 1, 1, 1 } },
				kind = {
					type = "building",
					footprint = { { 0, 0 }, { 24, 0 }, { 24, 18 }, { 0, 18 } },
					facade = facade,
				},
			})
			return table.concat(generated.warnings(), " | ")
		end
		local drawn = warned({ floors = 6, clutter = true })
		assert(string.find(drawn, "placeholder models in use for: .*stair_hut"), drawn)
		local swapped = warned({ floors = 6, clutter = true, slots = { roof = { prefab = "nothing" } } })
		assert(not string.find(swapped, "stair_hut"), swapped)
	end,

	-- Every intersection with a sidewalk gets one street name sign.
	intersections_get_a_street_sign = function()
		places.block(50)
		places.fill("midtown")
		assert((marks().name or 0) >= 1, "no street name sign")
	end,

	-- House lots pick an American house type: porches, garages and
	-- chimneys come with the type.
	house_types_bring_porches_garages_and_chimneys = function()
		places.block(60)
		places.fill("houses")
		local porch, garage, types = 0, 0, {}
		for _, e in map.list() do
			local f = e.kind.type == "building" and e.kind.facade
			if f then
				if f.porch then
					porch += 1
				end
				if f.fittings and f.fittings.garage_door then
					garage += 1
				end
				types[`{f.floors}/{f.roof_shape}`] = true
			end
		end
		local kinds = 0
		for _ in types do
			kinds += 1
		end
		assert(porch + garage >= 2, `{porch} porches and {garage} garages`)
		assert(kinds >= 2, "every house is the same type")
		local n = marks()
		assert((n.gd or 0) == garage, `{n.gd} garage doors for {garage} garages`)
	end,

	-- A downtown tower has a base, a shaft and a top: bands over its floors.
	towers_have_a_base_and_a_top = function()
		places.block(50)
		places.fill("downtown")
		local towers, composed = 0, 0
		for _, e in map.list() do
			local f = e.kind.type == "building" and e.kind.facade
			if f and f.floors and f.floors >= 6 then
				towers += 1
				if f.bands and #f.bands > 0 then
					composed += 1
				end
			end
		end
		assert(towers > 0 and composed >= towers * 0.6, `{composed} of {towers} towers composed`)
	end,

	-- The inside of a midtown block is back yards and a garden or a court.
	midtown_blocks_have_yards_behind = function()
		places.block(50)
		places.fill("midtown")
		local yards = 0
		for _, e in map.list() do
			if e.kind.type == "ground" and (string.find(e.name, "Back yard", 1, true) or string.find(e.name, "Garden", 1, true)) then
				yards += 1
			end
		end
		assert(yards >= 2, `{yards} yards and gardens`)
	end,

	house_lots_get_mailboxes = function()
		places.block(60)
		places.fill("houses")
		local mail = 0
		for _, e in map.list() do
			if e.kind.type == "ground" then
				for _, item in e.kind.items or {} do
					if item.kind == "mailbox" then
						mail += 1
					end
				end
			end
		end
		assert(mail >= 3, `{mail} mailboxes`)
	end,
}
