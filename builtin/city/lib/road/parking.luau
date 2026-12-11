-- Street parking bays in each road's parking lanes (`profile.parking`).
--
--   local parking = require("road/parking")
--   parking.bays(net, stops) -> {{at, heading, size, kind = "street", owner, access}}
--       stops: road/transit.stops(net), whose stretches stay clear.
-- A lane under 4.5 m wide parks cars along the kerb, 6 m bays; a wider one
-- parks them nose to the kerb, 2.5 m bays. Bays keep clear of crosswalks and
-- stop lines, of a turn lane that takes the parking lane, of ramps' ways in
-- and of bus and tram stops. `access` is on the traffic lane nearest the bay.
local vec = require("@std/vec")
local ax = require("road/axis")
local pgeo = require("road/profile_geo")
local place = require("road/place")
local network = require("road/network")
local transit = require("road/transit")

local right = vec.right

local M = {}

M.ALONG = 6
M.ACROSS = 2.5
-- Wider lanes park nose to the kerb.
M.NOSE_IN = 4.5
-- Clear of a stop this far either way.
local STOP_CLEAR = 15

local function heading(d)
	return math.deg(math.atan2(d[1], d[2]))
end

function M.bays(net, stops)
	local out = {}
	for index, road in net.roads do
		local p = road.profile
		if p.parking <= 0 or p.traffic == false or p.rail or road.slip then
			continue
		end
		local from, to = road.setback[1], road.axis.length - road.setback[2]
		local ends = network.ends(net, road)
		local margin = {}
		for e = 1, 2 do
			margin[e] = if ends[e] == "open" then 1 else network.STOP + 1.5
		end
		local half = pgeo.width(p) / 2
		local lines = transit.lines(p)
		local openings = network.openings(net, index)
		local pocket = pgeo.pocket(p)
		local nose = p.parking >= M.NOSE_IN
		local step = if nose then M.ACROSS else M.ALONG
		for _, side in { -1, 1 } do
			local low, high = from + margin[1], to - margin[2]
			-- A right-turn pocket takes the parking lane before a stop.
			if pocket == 1 and to - from > p.turn_lane + 2 * network.STOP then
				if side > 0 and ends[2] == "stop" then
					high = math.min(high, to - p.turn_lane - 1)
				elseif side < 0 and ends[1] == "stop" then
					low = math.max(low, from + p.turn_lane + 1)
				end
			end
			if high - low < step then
				continue
			end
			local blocked = {}
			for _, o in openings do
				if o.slip.side == side then
					local sp = place.span(o.slip)
					local g = o.gap or sp
					table.insert(blocked, { math.min(sp[1], g[1]) - 2, math.max(sp[2], g[2]) + 2 })
				end
			end
			for _, stop in stops do
				if stop.road == road.id and stop.side == side then
					table.insert(blocked, { stop.s - STOP_CLEAR, stop.s + STOP_CLEAR })
				end
			end
			local offset = side * (half - p.parking / 2)
			-- The traffic lane nearest the bays.
			local lane = nil
			for _, l in lines do
				if lane == nil or math.abs(l.offset - offset) < math.abs(lane.offset - offset) then
					lane = l
				end
			end
			if lane == nil then
				continue
			end
			local count = math.floor((high - low) / step)
			local first = low + ((high - low) - count * step) / 2 + step / 2
			for k = 0, count - 1 do
				local s = first + k * step
				local clear = true
				for _, b in blocked do
					if s + step / 2 > b[1] and s - step / 2 < b[2] then
						clear = false
						break
					end
				end
				if not clear then
					continue
				end
				local x = ax.sample(road.axis, s)
				local facing, size
				if nose then
					local r = right(x.d)
					facing = { r[1] * side, r[2] * side }
					size = { M.ACROSS, math.min(p.parking, 5.5) }
				else
					facing = { x.d[1] * lane.travel, x.d[2] * lane.travel }
					size = { math.min(p.parking, M.ACROSS), M.ALONG }
				end
				table.insert(out, {
					at = ax.point(x, offset, 0),
					heading = heading(facing),
					size = size,
					kind = "street",
					owner = road.id,
					access = ax.point(x, lane.offset, 0),
				})
			end
		end
	end
	return out
end

return M
