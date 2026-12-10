-- The `building_interior` op: make a building walkable and write its built-in
-- floor plans into it, to be edited. The layout is the one the building
-- generator uses (lib/interior/plan), on any footprint and with setbacks.
local net = require("ops/net")
local plan = require("interior/plan")
local outline = require("building/outline")
local facade_lib = require("building/facade")

-- Empty lists would reach the map as objects, so they are left out.
local function prune(t)
	for key, value in t do
		if type(value) == "table" then
			if next(value) == nil then
				t[key] = nil
			else
				prune(value)
			end
		end
	end
	return t
end

return function(args)
	local id = args.id
	local building = map.get(id) or net.fail(`no entity \`{id}\``)
	local kind = building.kind
	if kind.type ~= "building" then
		net.fail(`\`{id}\` is not a building`)
	end
	if type(kind.garage) == "table" then
		net.fail(`\`{id}\` is a garage, which has no interior`)
	end
	local ring = {}
	for i, c in kind.footprint do
		local p = geo.transform({ c[1], 0, c[2] }, building.transform)
		ring[i] = { p[1], p[3] }
	end
	if geo.area(ring) < 0 then
		local turned = {}
		for i = #ring, 1, -1 do
			turned[#turned + 1] = ring[i]
		end
		ring = turned
	end
	local facade = facade_lib.resolve(kind.facade)
	-- Setbacks too small to make are warned about by the generator.
	local quiet = { out = { warn = function() end } }
	local tiers = outline.tiers(quiet, building, facade, ring)
	local front = outline.front(ring)
	local frame = plan.frame(ring, front, tiers, facade.floors)
		or net.fail(`\`{id}\`: a floor is too small inside its walls for an interior`)
	local door = plan.entrance(ring, front, facade) + frame.shift
	local plans = plan.plans(frame, facade, {}, door)
	local interior = kind.interior or {}
	interior.plans = prune(net.copy(plans))
	kind.interior = interior
	map.put(building)
end
