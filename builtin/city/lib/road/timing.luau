-- Signal timings: how long each phase of a signalled intersection shows
-- green and amber, and when people may cross.
--
--   local timing = require("road/timing")
--   timing.add(net, signals)   fills in each entry of road/lanes.signals(net):
--     cycle    seconds for the whole cycle
--     timings  one per entry of `phases` (zero-based alike): {green = the
--              phase's road ids, seconds (green), amber, red (all red after)}
--     walk     {{crossing = the road whose crosswalk it is (the walks
--              segments of kind "crossing" owned by it, with `signal` this
--              node), phase (zero-based), seconds (walk), clear (flashing
--              don't-walk, within the phase's green)}}
--   `phases` and `node` stay as they are.
-- Green grows with the lanes a phase lets go; a crossing's walk falls in the
-- phase whose traffic does not cross it, and its green is long enough to walk
-- the road at 1.2 m/s after at least 7 s of walk.
local presets = require("road/presets")
local util = require("road/util")
local walks = require("road/walks")

local M = {}

M.AMBER = 3
M.RED = 2
M.WALK = 7
M.PACE = 1.2

function M.add(net, signals)
	local by_id = {}
	for _, road in net.roads do
		by_id[road.id] = road
	end
	for _, entry in signals do
		local node = net.nodes[entry.node]
		if not node then
			continue
		end
		local lanes_in = {}
		for _, leg in node.legs do
			local road = net.roads[leg.road]
			local p = road.profile
			lanes_in[road.id] = math.max(lanes_in[road.id] or 0, if leg.e == 0 then p.lanes_back else p.lanes_forward)
		end
		local count = #entry.phases
		local greens = {}
		for k = 1, count do
			local most = 0
			for _, id in entry.phases[k] do
				most = math.max(most, lanes_in[id] or 0)
			end
			greens[k] = util.clamp(18 + 6 * most, 15, 45)
		end
		-- The roads people cross, each in the other phase.
		local walk = {}
		for k = 1, count do
			local other = if count >= 2 then (k % count) + 1 else k
			for _, id in entry.phases[k] do
				local road = by_id[id]
				if not road then
					continue
				end
				-- Only where its crosswalk is drawn, at this end.
				local cw = walks.crosswalk(net, road)
				if not ((road.from == entry.node and cw.head) or (road.to == entry.node and cw.tail)) then
					continue
				end
				local wide = presets.width(road.profile)
				local clear = math.ceil(wide / M.PACE)
				greens[other] = math.max(greens[other], M.WALK + clear)
				table.insert(walk, { crossing = id, phase = other - 1, clear = clear })
			end
		end
		for _, w in walk do
			w.seconds = greens[w.phase + 1] - w.clear
		end
		local timings = {}
		local cycle = 0
		for k = 1, count do
			local green = {}
			for _, id in entry.phases[k] do
				table.insert(green, id)
			end
			table.insert(timings, {
				green = util.array(green),
				seconds = greens[k],
				amber = M.AMBER,
				red = M.RED,
			})
			cycle += greens[k] + M.AMBER + M.RED
		end
		entry.cycle = cycle
		entry.timings = util.array(timings)
		if #walk > 0 then
			entry.walk = walk
		end
	end
	return signals
end

return M
