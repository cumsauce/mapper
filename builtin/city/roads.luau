-- Generator for the `road` and `road_node` kinds:
-- (Network::new, Network::build, lanes and signals) and the game data
-- (walks, parking, stops, routes, signal timings, level crossings). See
-- docs/generators.md and docs/cities.md.
return function(ctx)
	local util = require("road/util")
	util.setup(ctx)
	local network = require("road/network")
	local lanes = require("road/lanes")
	local walks = require("road/walks")
	local parking = require("road/parking")
	local transit = require("road/transit")
	local timing = require("road/timing")
	local crossing = require("road/crossing")
	local speed = require("road/speed")
	local net = network.new(ctx)
	-- Run as shards side by side (`shards` in plugin.json): each solves the
	-- network and draws its share of it; the first also publishes the
	-- network's warnings, transit and game data.
	network.build(net, ctx)
	if ctx.shard() ~= 1 then
		return
	end
	speed.warnings(net)
	for _, warning in net.warnings do
		ctx.out.warn(warning)
	end
	local stops = transit.stops(net)
	transit.draw(net, ctx, stops)
	local all = lanes.lanes(net)
	speed.annotate(net, all)
	ctx.out.data("lanes", all)
	ctx.out.data("signals", timing.add(net, lanes.signals(net)))
	-- Lists left out when empty: joined with what others publish.
	local function publish(name, list)
		if #list > 0 then
			ctx.out.data(name, list)
		end
	end
	publish("walks", walks.walks(net))
	publish("parking", parking.bays(net, stops))
	publish("stops", transit.clean(stops))
	publish("routes", transit.routes(net, all, stops))
	publish("crossings", crossing.data(net))
end
