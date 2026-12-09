-- Generator for the `road` and `road_node` kinds: 
-- (Network::new, Network::build, lanes and signals). See docs/generators.md.
return function(ctx)
	local util = require("road/util")
	util.setup(ctx)
	local network = require("road/network")
	local lanes = require("road/lanes")
	local net = network.new(ctx)
	for _, warning in net.warnings do
		ctx.out.warn(warning)
	end
	network.build(net, ctx)
	ctx.out.data("lanes", lanes.lanes(net))
	ctx.out.data("signals", lanes.signals(net))
end
