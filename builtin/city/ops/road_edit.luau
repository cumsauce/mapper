-- The `road_edit` op: change a road in place, keeping its ID. New `points`
-- redraw it as `road` draws one (meeting what it crosses or ends on); the
-- other fields change only what they name. Afterwards intersections no road
-- uses go and roads left meeting in twos that build alike join, as
-- `road_remove` does.
--   {"op": "road_edit", "id": "main-1", "preset": "avenue", "profile": {"parking": 2.5}}
local net = require("ops/net")
local edit = require("ops/edit")
local presets = require("road/presets")

return function(args)
	local road = edit.road(args.id)
	local id = road.id
	local k = road.kind
	local grade = args.max_grade
	if grade ~= nil and not (grade >= 0.005 and grade <= 1) then
		net.fail("max_grade is rise over run, 0.005 to 1")
	end
	local profile = nil
	if args.preset ~= nil then
		profile = presets.preset(args.preset) or net.fail(`no road preset \`{args.preset}\``)
	elseif args.profile ~= nil then
		profile = presets.profile(net.copy(k.profile or {}))
	end
	if profile then
		for key, value in args.profile or {} do
			profile[key] = value
		end
		profile = net.clean(presets.profile(profile))
	end
	local name = args.name or road.name
	local radius = args.radius or k.radius
	local spiral = args.spiral or k.spiral
	local furniture = k.furniture
	if args.furniture ~= nil then
		furniture = net.list(args.furniture)
	end
	local ends = { k.from, k.to }
	if args.points ~= nil then
		if k.merge then
			net.fail(`\`{id}\` is a ramp; change its via points with an ordinary edit`)
		end
		local before = {}
		for _, e in map.list("road") do
			before[e.id] = true
		end
		map.delete(id)
		net.draw({
			id = edit.base(id),
			first = id,
			name = name,
			points = args.points,
			profile = profile or net.clean(presets.profile(net.copy(k.profile or {}))),
			radius = radius or 30,
			spiral = spiral or 12,
			furniture = furniture,
			snap = args.snap or 3,
			drape = args.drape or false,
			max_grade = grade,
		})
		if not map.has(id) then
			net.fail("the new points make no road: they all meet at one place")
		end
		local pieces = { id }
		for _, e in map.list("road") do
			if not before[e.id] and e.id ~= id then
				pieces[#pieces + 1] = e.id
			end
		end
		net.rehost(id, pieces)
	else
		local e = net.copy(road)
		e.name = name
		if profile then
			e.kind.profile = profile
		end
		e.kind.radius = radius
		e.kind.spiral = spiral
		e.kind.furniture = net.list(furniture)
		map.put(e)
	end
	edit.tidy(ends)
end
