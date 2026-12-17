-- The `road_pits` op: open a terrain under the pits cut in the roads (road profile `pits`), at
-- every level of detail, leaving its heights alone. `road_conform` does this too; this is for a
-- map whose ground is already levelled.
local network = require("road/network")
local pit = require("road/pit")

return function(args)
	local net = network.new(require("ops/mapctx")())
	terrain.open(args.terrain, pit.rings(net))
end
