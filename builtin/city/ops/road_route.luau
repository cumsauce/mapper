-- The `road_route` op: a way over a terrain that keeps the grade down, built
-- as a road. The search itself is the `terrain.route` native.
--   {"op": "road_route", "id": "pass", "terrain": "ground", "from": [-90, 0], "to": [90, 0]}
local net = require("ops/net")
local presets = require("road/presets")
local network = require("road/network")

return function(args)
	local name = args.preset or "street"
	local profile = presets.preset(name) or net.fail(`no road preset \`{name}\``)
	-- Ground the roads already cover costs less.
	local favored = {}
	for _, road in network.new(require("ops/mapctx")()).roads do
		for _, station in road.axis.stations do
			favored[#favored + 1] = station.p
		end
	end
	local points = terrain.route(args.terrain, args.from, args.to, args.max_grade or 0.1, args.water, favored)
	net.draw({
		id = args.id,
		points = points,
		profile = profile,
		radius = 25,
		spiral = 10,
		snap = 3,
		drape = false,
	})
end
