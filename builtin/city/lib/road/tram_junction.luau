-- Tram rails across junctions: where two or more legs of a road_node carry
-- `profile.tram`, the rails follow the tram lanes' ways through it (straight
-- on and the turns lanes.json allows), painted into the junction's pavement,
-- and the contact wire runs on over the straight ways. Roundabouts are left
-- out (road/network warns).
--
--   local tj = require("road/tram_junction")
--   tj.prepare(net)        sets node.tram_legs and node.tram_paths =
--                          {{points: {V3}, through: boolean}} on each node
--   tj.floor(node, profile, pavement: {V2}, drawing) -> boolean
--       the pavement with the rails in it; false when it has none to carry
--       (the caller draws its plain floor)
--   tj.wires(node, drawing)  contact wires over the straight ways
local marks = require("road/marks")
local tram = require("road/tram")

local M = {}

-- Most marks one piece of pavement holds (marks.MARKS, with room to spare).
local LIMIT = 120
-- Points along a turning way.
local STEPS = 6

local function heading(a, b)
	return { b[1] - a[1], b[2] - a[2], b[3] - a[3] }
end

-- Drops the middle points of straight runs.
local function straighten(points)
	local out = { points[1] }
	for k = 2, #points - 1 do
		local a, b, c = out[#out], points[k], points[k + 1]
		local u, v = heading(a, b), heading(b, c)
		local cross = u[1] * v[3] - u[3] * v[1]
		local dot = u[1] * v[1] + u[3] * v[3]
		if math.abs(math.atan2(cross, dot)) > 0.01 then
			table.insert(out, b)
		end
	end
	table.insert(out, points[#points])
	return out
end

function M.prepare(net)
	for _, id in net.order do
		local node = net.nodes[id]
		local n = 0
		for _, leg in node.legs do
			local p = net.roads[leg.road].profile
			if p.tram == true and p.traffic ~= false then
				n += 1
			end
		end
		node.tram_legs = n
		node.tram_paths = {}
	end
	local lanes = require("road/lanes")
	local all = lanes.lanes(net)
	-- The lane each link through a junction comes from (next is zero-based).
	local source = {}
	for _, lane in all do
		for _, k in lane.next do
			source[k + 1] = lane
		end
	end
	for i, link in all do
		local node = net.nodes[link.on]
		if not link.tram or not node or node.tram_legs < 2 or node.control == "roundabout" then
			continue
		end
		local from, to = source[i], all[link.next[1] + 1]
		if not from or not to or #from.points < 2 or #to.points < 2 then
			continue
		end
		local a, b = from.points, to.points
		local p, q = link.points[1], link.points[#link.points]
		local points = { p }
		for _, v in lanes.hermite(p, heading(a[#a - 1], a[#a]), q, heading(b[1], b[2]), STEPS) do
			table.insert(points, v)
		end
		table.insert(node.tram_paths, { points = straighten(points), through = link.turn == "through" })
	end
end

local function bounds(xs, zs)
	return {
		math.min(table.unpack(xs)),
		math.min(table.unpack(zs)),
		math.max(table.unpack(xs)),
		math.max(table.unpack(zs)),
	}
end

local function overlaps(a, b)
	return a[1] <= b[3] and b[1] <= a[3] and a[2] <= b[4] and b[2] <= a[4]
end

-- A convex polygon cut to a box {x0, z0, x1, z1}.
local function clip(poly, box)
	local planes = {
		function(p)
			return p[1] - box[1]
		end,
		function(p)
			return box[3] - p[1]
		end,
		function(p)
			return p[2] - box[2]
		end,
		function(p)
			return box[4] - p[2]
		end,
	}
	for _, inside in planes do
		local out = {}
		local n = #poly
		for k = 1, n do
			local a, b = poly[k], poly[k % n + 1]
			local da, db = inside(a), inside(b)
			if da >= 0 then
				table.insert(out, a)
			end
			if (da >= 0) ~= (db >= 0) then
				local t = da / (da - db)
				table.insert(out, { a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t })
			end
		end
		poly = out
		if #poly < 3 then
			return poly
		end
	end
	return poly
end

function M.floor(node, profile, pavement, drawing)
	local paths = node.tram_paths
	if not paths or #paths == 0 or #pavement < 3 or not marks.accepts(profile.asphalt) then
		return false
	end
	local list = {}
	for _, path in paths do
		for _, m in tram.rails_along(path.points) do
			local r, q = m.rect, m["repeat"]
			table.insert(list, { mark = m, box = bounds({ r[1], r[3], q[1] }, { r[2], r[4], q[2] }) })
		end
	end
	local xs, zs = {}, {}
	for _, p in pavement do
		table.insert(xs, p[1])
		table.insert(zs, p[2])
	end
	-- Pieces of pavement, each holding few enough marks.
	local leaves = {}
	local function split(box, items, depth)
		if #items <= LIMIT or depth >= 6 then
			table.insert(leaves, { box = box, items = items })
			return
		end
		local mx, mz = (box[1] + box[3]) / 2, (box[2] + box[4]) / 2
		for _, sub in {
			{ box[1], box[2], mx, mz },
			{ mx, box[2], box[3], mz },
			{ box[1], mz, mx, box[4] },
			{ mx, mz, box[3], box[4] },
		} do
			local inside = {}
			for _, item in items do
				if overlaps(item.box, sub) then
					table.insert(inside, item)
				end
			end
			split(sub, inside, depth + 1)
		end
	end
	split(bounds(xs, zs), list, 0)
	local y = node.y
	local triangles = geo.triangulate(pavement)
	for _, leaf in leaves do
		local here = {}
		for _, item in leaf.items do
			table.insert(here, item.mark)
		end
		-- One seed for all, so the age runs on unbroken from piece to piece.
		local material = marks.material({
			materials = { profile.asphalt },
			recipe = {
				age = profile.weather,
				grain = profile.grain,
				wear = profile.wear,
				seed = geo.seed(node.id),
				marks = here,
			},
		})
		for _, t in triangles do
			local poly = { pavement[t[1]], pavement[t[2]], pavement[t[3]] }
			local box = bounds({ poly[1][1], poly[2][1], poly[3][1] }, { poly[1][2], poly[2][2], poly[3][2] })
			if not overlaps(box, leaf.box) then
				continue
			end
			poly = clip(poly, leaf.box)
			for k = 2, #poly - 1 do
				local a, b, c = poly[1], poly[k], poly[k + 1]
				drawing:triangle(material, { { a[1], y, a[2] }, { b[1], y, b[2] }, { c[1], y, c[2] } }, { 0, 1, 0 })
			end
		end
	end
	return true
end

function M.wires(node, drawing)
	for _, path in node.tram_paths or {} do
		if path.through then
			local p, q = path.points[1], path.points[#path.points]
			tram.wire(drawing, { p[1], p[2] + tram.CONTACT, p[3] }, { q[1], q[2] + tram.CONTACT, q[3] })
		end
	end
end

return M
