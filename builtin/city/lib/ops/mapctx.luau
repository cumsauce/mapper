-- A generator's `ctx` over the live map, so ops can read the road network
-- with the same code that draws it:
--
--   local ctx = require("ops/mapctx")()
--   local net = require("road/network").new(ctx)
return function()
	local ctx = {
		entities = function(kind)
			return map.list(kind)
		end,
		get = function(id)
			return map.get(id)
		end,
	}
	require("road/util").setup(ctx)
	return ctx
end
