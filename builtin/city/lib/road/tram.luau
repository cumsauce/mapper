-- Tram tracks: grooved rails in a road's innermost lanes, and the poles and
-- wires over them.
--
--   local tram = require("road/tram")
--   tram.GAUGE                                    standard gauge, 1.435 m
--   tram.tracks(profile, divide, median) -> {{center, travel}}
--       the middle of each track across the road, one in the innermost lane
--       each way that has lanes.
--   tram.marks(tracks, {from, to}) -> {Mark}      the grooved rails as paint
--   tram.dress(road, placer)                      `tram_pole`s both sides,
--       a span wire between each pair and a contact wire over each track.
local ax = require("road/axis")
local marks = require("road/marks")
local pgeo = require("road/profile_geo")
local props = require("props")
local place = require("road/place")

local M = {}

M.GAUGE = 1.435
local STEEL = "#9c9a95"
local GROOVE = "#1d1c1b"
local WIRE = "#1b1b1b"
-- Contact wire height over the rails, and the span wires a little above.
local CONTACT = 5.8
local SPAN = 6.3

function M.on(profile)
	return profile.tram == true and profile.traffic ~= false
end

function M.tracks(profile, divide, median)
	local out = {}
	if not M.on(profile) then
		return out
	end
	local half_lane = profile.lane_width / 2
	if profile.lanes_forward > 0 then
		table.insert(out, { divide + median + half_lane, 1 })
	end
	if profile.lanes_back > 0 then
		table.insert(out, { divide - median - half_lane, -1 })
	end
	return out
end

function M.marks(tracks, range)
	local out = {}
	local from, to = range[1], range[2]
	if to - from < 0.1 then
		return out
	end
	for _, track in tracks do
		for _, side in { -1, 1 } do
			local x = track[1] + side * M.GAUGE / 2
			local head = marks.paint(STEEL, { x - 0.035, x + 0.035 }, { from, to })
			head.metallic = 0.85
			head.roughness = 0.3
			head.height = 0.002
			head.wears = false
			table.insert(out, head)
			-- The groove on the inside of the head.
			local g = x - side * 0.05
			local groove = marks.paint(GROOVE, { g - 0.015, g + 0.015 }, { from, to })
			groove.height = -0.015
			groove.roughness = 0.9
			groove.wears = false
			table.insert(out, groove)
		end
	end
	return out
end

local function thin(d, a, b, up)
	-- A wire as a narrow ribbon seen from above and below.
	local dx, dz = b[1] - a[1], b[3] - a[3]
	local l = math.sqrt(dx * dx + dz * dz)
	if l < 1e-3 then
		return
	end
	local w = 0.015
	local n = { -dz / l * w, dx / l * w }
	local p = {
		{ a[1] - n[1], a[2], a[3] - n[2] },
		{ b[1] - n[1], b[2], b[3] - n[2] },
		{ b[1] + n[1], b[2], b[3] + n[2] },
		{ a[1] + n[1], a[2], a[3] + n[2] },
	}
	d:quad(WIRE, p, { 0, 1, 0 })
	d:quad(WIRE, { p[4], p[3], p[2], p[1] }, { 0, -1, 0 })
	local s = { a[1], a[2] + up, a[3] }
	local e = { b[1], b[2] + up, b[3] }
	d:quad(WIRE, { a, b, e, s }, { n[1], 0, n[2] })
end

function M.dress(road, placer)
	local profile = road.profile
	if not M.on(profile) then
		return
	end
	local every = props.spacing(profile, "tram_pole")
	if not every then
		return
	end
	local axis, owner = road.axis, road.entity
	local from, to = road.setback[1], axis.length - road.setback[2]
	if to - from < 2 then
		return
	end
	local half = pgeo.width(profile) / 2
	local median = profile.median / 2
	local divide = pgeo.divide_of(profile, half, median)
	local tracks = M.tracks(profile, divide, median)
	local up = if profile.sidewalk > 0 then profile.curb_height else 0
	local out = if profile.sidewalk > 0 then 0.45 else 0.6
	local d = placer.drawing
	local last = nil
	local s = from + math.min(every / 2, (to - from) / 2)
	local n = 0
	while s < to and n < 2000 do
		local x = ax.sample(axis, s)
		local feet = {}
		for _, side in { -1, 1 } do
			local base = ax.point(x, side * (half + out), up)
			local facing = { x.d[2] * side, -x.d[1] * side }
			placer:stand(owner, profile, "tram_pole", `{owner.id}#tram_pole{place.bit(side)}-{n}`, base, facing)
			feet[side] = base
		end
		local a, b = feet[-1], feet[1]
		thin(d, { a[1], x.y + SPAN, a[3] }, { b[1], x.y + SPAN, b[3] }, 0.03)
		local wires = {}
		for k, track in tracks do
			wires[k] = ax.point(x, track[1], CONTACT)
			-- A dropper from the span wire to the contact wire.
			local top = ax.point(x, track[1], SPAN - 0.02)
			thin(d, { top[1], wires[k][2], top[3] }, { top[1] + x.d[1] * 0.03, wires[k][2], top[3] + x.d[2] * 0.03 }, SPAN - CONTACT)
		end
		if last then
			for k in tracks do
				thin(d, last[k], wires[k], 0.02)
			end
		end
		last = wires
		s += math.max(every, 5)
		n += 1
	end
end

return M
