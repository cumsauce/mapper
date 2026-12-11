-- The generic art (lib/art, made in Modeler) dresses the city: plant on flat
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
		local mark = string.match(id, "#(%a+)%d")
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
