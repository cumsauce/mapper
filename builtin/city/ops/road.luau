-- The `road` op: a road through world points, joining the roads and
-- intersections it crosses or ends on.
--   {"op": "road", "id": "main", "preset": "avenue", "points": [[-100, 0, 0], [80, 0, 60]]}
local net = require("ops/net")
local presets = require("road/presets")

return function(args)
	local grade = args.max_grade
	if grade ~= nil and not (grade >= 0.005 and grade <= 1) then
		net.fail("max_grade is rise over run, 0.005 to 1")
	end
	local name = args.preset or "street"
	local profile = presets.preset(name) or net.fail(`no road preset \`{name}\``)
	for key, value in args.profile or {} do
		profile[key] = value
	end
	net.draw({
		id = args.id,
		name = args.name,
		points = args.points,
		profile = presets.profile(profile),
		radius = args.radius or 30,
		spiral = args.spiral or 12,
		furniture = args.furniture,
		snap = args.snap or 3,
		drape = args.drape or false,
		max_grade = grade,
	})
end
