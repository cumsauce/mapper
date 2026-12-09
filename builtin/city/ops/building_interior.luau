-- The `building_interior` op: make a building walkable and write its built-in
-- floor plans into it, to be edited. The layout is the one the building
-- generator uses (lib/interior/plan).
local v = require("vec")
local net = require("ops/net")
local plan = require("interior/plan")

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
	local n = #ring
	local function side(i)
		return v.length(v.sub(ring[(i + 1) % n + 1], ring[i % n + 1]))
	end
	-- The longest wall gets the door; the last of equals, counted from 0.
	local front = 0
	for i = 1, n - 1 do
		if side(i) >= side(front) then
			front = i
		end
	end
	local function corner(i)
		return ring[(front + i) % n + 1]
	end
	local square = n == 4
	if square then
		for i = 0, 3 do
			local a, b, c = corner(i), corner(i + 1), corner(i + 2)
			if math.abs(v.dot(v.unit(v.sub(b, a)), v.unit(v.sub(c, b)))) >= 0.05 then
				square = false
			end
		end
	end
	if not square then
		net.fail(`\`{id}\`: only rectangular footprints can have an interior`)
	end
	local frame = { width = side(front), depth = v.length(v.sub(corner(2), corner(1))) }
	local facade = kind.facade
	local width = frame.width
	local bays = math.max(math.floor(width / facade.bay), 1)
	local door = math.floor(bays / 2) * (width / bays) + width / bays / 2
	local plans = plan.plans(frame, facade, {}, door)
	local interior = kind.interior or {}
	interior.plans = prune(net.copy(plans))
	kind.interior = interior
	map.put(building)
end
