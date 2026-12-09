-- The `weathering` op: age roads and buildings at once, 0 new to 1 badly worn.
--   {"op": "weathering", "amount": 0.8}
local net = require("ops/net")

return function(args)
	local amount = args.amount
	if not (amount >= 0 and amount <= 1) then
		net.fail("amount is 0 to 1")
	end
	local only = nil
	for _, id in args.ids or {} do
		if not map.has(id) then
			net.fail(`no entity \`{id}\``)
		end
		only = only or {}
		only[id] = true
	end
	for _, e in map.list("road") do
		if only == nil or only[e.id] then
			e.kind.profile.weather = amount
			map.put(e)
		end
	end
	for _, e in map.list("building") do
		if only == nil or only[e.id] then
			e.kind.facade = e.kind.facade or {}
			e.kind.facade.weather = amount
			map.put(e)
		end
	end
end
