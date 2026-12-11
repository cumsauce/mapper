-- Tunnel portals: the headwall where a road passes from open ground into a
-- tunnel and where it comes out. A frame of boxes (two pilasters and a lintel
-- over the lanes, capped) stands just outside the cut face, aligned to the
-- road; the clear opening matches the bore `dress.tunnel` lines, ~5 m high.
-- The terrain around the mouth is graded by `road_conform` (the ground is
-- opened there); this only stands the wall.
--
--   local portal = require("road/portal")
--   portal.enabled(profile) -> boolean       profile.portals, default true
--   portal.add(net, index, placer, runs)     runs = what dress.tunnel returned
--       Stands a portal at each end of a tunnel run that lies inside the road
--       (not at its first or last meter, where an intersection or the road's
--       own end is). `profile.props.tunnel_portal` ({asset|prefab}) replaces
--       the built-in one with a model whose origin is on the road at the
--       mouth and +Z points out of the tunnel; `{off = true}` leaves it out.
local vec = require("@std/vec")
local ax = require("road/axis")
local presets = require("road/presets")

local right = vec.right

local M = {}

M.COLOR = "#a29f98"
-- Clear height inside the mouth.
local BORE = 5
-- Pilaster width, lintel and cap thickness, wall depth along the road.
local POST, LINTEL, CAP, DEPTH = 1.2, 1.2, 0.3, 0.8
-- Clearance from the cut face so no two faces share a plane.
local GAP = 0.05

function M.enabled(profile)
	if profile.portals == false then
		return false
	end
	local set = profile.props and profile.props.tunnel_portal
	return not (set and set.off)
end

-- A box in the mouth's own axes (u across, v up, w out of the tunnel),
-- drawn as six quads with outward normals.
local function box(d, base, r, f, u0, u1, v0, v1, w0, w1)
	local flip = (r[1] * f[2] - r[2] * f[1]) < 0
	local function world(u, v, w)
		return { base[1] + r[1] * u + f[1] * w, base[2] + v, base[3] + r[2] * u + f[2] * w }
	end
	local function face(corners, normal)
		local pts = {}
		for i, c in corners do
			pts[if flip then #corners + 1 - i else i] = world(c[1], c[2], c[3])
		end
		local n = { r[1] * normal[1] + f[1] * normal[3], normal[2], r[2] * normal[1] + f[2] * normal[3] }
		d:quad(M.COLOR, pts, n)
	end
	face({ { u1, v0, w1 }, { u1, v0, w0 }, { u1, v1, w0 }, { u1, v1, w1 } }, { 1, 0, 0 })
	face({ { u0, v0, w0 }, { u0, v0, w1 }, { u0, v1, w1 }, { u0, v1, w0 } }, { -1, 0, 0 })
	face({ { u0, v1, w1 }, { u1, v1, w1 }, { u1, v1, w0 }, { u0, v1, w0 } }, { 0, 1, 0 })
	face({ { u0, v0, w0 }, { u1, v0, w0 }, { u1, v0, w1 }, { u0, v0, w1 } }, { 0, -1, 0 })
	face({ { u0, v0, w1 }, { u1, v0, w1 }, { u1, v1, w1 }, { u0, v1, w1 } }, { 0, 0, 1 })
	face({ { u1, v0, w0 }, { u0, v0, w0 }, { u0, v1, w0 }, { u1, v1, w0 } }, { 0, 0, -1 })
end

-- The headwall at mouth station `e` (a ax.sample), `out` +1 or -1 being the
-- way along the axis that leaves the tunnel.
function M.wall(d, e, out, wide)
	local base = ax.point(e, 0, 0)
	local f = { e.d[1] * out, e.d[2] * out }
	local r = right(e.d)
	local w0, w1 = GAP, GAP + DEPTH
	local top = BORE + LINTEL
	for _, side in { -1, 1 } do
		local u0, u1 = side * wide, side * (wide + POST)
		box(d, base, r, f, math.min(u0, u1), math.max(u0, u1), -0.3, top, w0, w1)
	end
	box(d, base, r, f, -wide, wide, BORE, top, w0, w1)
	local lip = wide + POST + CAP
	box(d, base, r, f, -lip, lip, top, top + CAP, w0, w1 + CAP)
end

function M.add(net, index, placer, runs)
	local road = net.roads[index]
	local profile, axis, owner = road.profile, road.axis, road.entity
	if not M.enabled(profile) or rawget(placer, "dry") then
		return
	end
	local wide = presets.width(profile) / 2 + profile.sidewalk + 0.4
	local n = 0
	for _, run in runs do
		for _, end_ in { { run[1], -1 }, { run[2], 1 } } do
			local s, out = end_[1], end_[2]
			if s < 0.5 or s > axis.length - 0.5 then
				continue
			end
			local e = ax.sample(axis, s)
			local id = `{owner.id}#portal{n}`
			n += 1
			local base = ax.point(e, 0, 0)
			local facing = { e.d[1] * out, e.d[2] * out }
			if not placer:model(owner, profile, "tunnel_portal", id, base, facing, 1) then
				M.wall(placer.drawing, e, out, wide)
			end
		end
	end
end

return M
