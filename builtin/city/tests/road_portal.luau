-- Tunnel portals: a road under a hill gets a headwall at each mouth.
local t = require("test/shapes")
local portal = require("road/portal")

local function hill(profile)
	for _, e in map.list() do
		map.delete(e.id)
	end
	t.shape({
		{ op = "terrain_create", id = "land", center = { 0, 0, 0 }, size = { 240, 200 }, spacing = 4 },
		{ op = "terrain_sculpt", id = "land", mode = "raise", at = { 0, 0 }, radius = 60, amount = 24 },
		{ op = "road", id = "a", profile = profile, points = { { -110, 0, 0 }, { 110, 0, 0 } } },
		{ op = "road_conform", terrain = "land" },
	})
end

-- Every vertex of the road's own mesh at the height of the portal's lintel
-- and cap (the bore wall and lamps stay under 5 m): the portal stone, whose
-- colour the road's weathering changes.
local function stone()
	local out = {}
	for _, m in generated.meshes({ entity = "a-1" }) do
		for _, p in m.positions do
			if p[2] > 5.9 and p[2] < 6.6 then
				table.insert(out, p)
			end
		end
	end
	return out
end

-- The stone a portal adds: the vertices `stone()` finds with the profile,
-- less those it finds with portals off (the tunnel's own cut face reaches
-- that height too).
local function added(profile)
	hill({ portals = false })
	local seen = {}
	for _, p in stone() do
		seen[string.format("%.2f,%.2f,%.2f", p[1], p[2], p[3])] = true
	end
	hill(profile)
	local out = {}
	for _, p in stone() do
		if not seen[string.format("%.2f,%.2f,%.2f", p[1], p[2], p[3])] then
			table.insert(out, p)
		end
	end
	return out
end

return {
	a_tunnel_has_a_portal_at_each_mouth = function()
		local points = added(nil)
		assert(#points > 0, "no portal stone")
		local west, east, tall = 0, 0, 0
		for _, p in points do
			assert(math.abs(p[1]) > 15, `portal stone at x = {p[1]} stands in the hill, not at a mouth`)
			if p[1] < 0 then
				west += 1
			else
				east += 1
			end
			tall = math.max(tall, p[2])
		end
		assert(west > 0 and east > 0, `portals west {west}, east {east}`)
		assert(tall >= 5, `the portal is only {tall} m high`)
	end,

	portals_false_leaves_the_mouths_bare = function()
		assert(#added({ portals = false }) == 0, "portals drawn with portals = false")
		assert(#added({ props = { tunnel_portal = { off = true } } }) == 0, "portals drawn with the prop off")
	end,

	a_portal_prop_model_replaces_the_wall = function()
		assert(#added({ props = { tunnel_portal = { asset = "portal.glb" } } }) == 0, "built-in wall drawn beside the model")
		local n = 0
		for _, e in generated.entities("linked_prop") do
			if string.find(e.id, "#portal", 1, true) then
				n += 1
			end
		end
		assert(n == 2, `{n} portal models`)
	end,

	portals_do_not_z_fight = function()
		hill(nil)
		local found = generated.coincident()
		assert(#found == 0, `{#found} coincident pairs, first {found[1] and found[1].entity_a}`)
	end,
}
