-- The `race_course` kind: draws nothing. Publishes the course record and warns
-- when its checkpoints are out of order or stand off the roads it names.
local M = {}

-- Plan distance from {x, z} to the polyline through `stations`.
local function off(stations, x, z)
	local best = math.huge
	for i = 1, #stations - 1 do
		local a, b = stations[i].p, stations[i + 1].p
		local dx, dz = b[1] - a[1], b[2] - a[2]
		local len2 = dx * dx + dz * dz
		local t = if len2 > 0 then math.clamp(((x - a[1]) * dx + (z - a[2]) * dz) / len2, 0, 1) else 0
		local ex, ez = a[1] + dx * t - x, a[2] + dz * t - z
		best = math.min(best, math.sqrt(ex * ex + ez * ez))
	end
	return best
end

function M.build(ctx, e)
	local k = e.kind
	local gates = {}
	local last
	for _, id in k.checkpoints do
		local c = ctx.get(id)
		if c == nil or c.kind.type ~= "checkpoint" then
			ctx.out.warn(`{e.id}: \`{id}\` is not a checkpoint`)
		else
			gates[#gates + 1] = c
			if last and c.kind.index <= last then
				ctx.out.warn(`{e.id}: checkpoint \`{id}\` has index {c.kind.index}, not past {last}`)
			end
			last = c.kind.index
		end
	end
	local length = 0
	if #k.roads > 0 then
		local util = require("@city/road/util")
		util.setup(ctx)
		local net = require("@city/road/network").new(ctx)
		local found = {}
		for _, road in net.roads do
			found[road.id] = road
		end
		local axes = {}
		for _, id in k.roads do
			local road = found[id]
			if road then
				length += road.axis.length
				axes[#axes + 1] = road.axis.stations
			else
				ctx.out.warn(`{e.id}: \`{id}\` is not a road between two intersections`)
			end
		end
		for _, c in gates do
			local p = c.transform.translation
			local near = math.huge
			for _, stations in axes do
				near = math.min(near, off(stations, p[1], p[3]))
			end
			-- Stations are every 4 m, so a curve's chord sags up to a meter.
			if #axes > 0 and near > c.kind.width / 2 + 1 then
				ctx.out.warn(`{e.id}: checkpoint \`{c.id}\` is {string.format("%.1f", near)} m from the road`)
			end
		end
	else
		for i = 2, #gates do
			local a, b = gates[i - 1].transform.translation, gates[i].transform.translation
			length += math.sqrt((b[1] - a[1]) ^ 2 + (b[3] - a[3]) ^ 2)
		end
	end
	return { kind = "course", id = e.id, laps = k.laps, checkpoints = k.checkpoints, length = length }
end

return M
