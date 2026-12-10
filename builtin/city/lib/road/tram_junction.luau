-- Tram rails across junctions: where two or more legs of a road_node carry
-- `profile.tram`, the rails follow the tram lanes' ways through it (straight
-- on and the turns lanes.json allows), painted into the junction's pavement.
-- At a roundabout the rails keep to the tram lanes' circle, the innermost:
-- a curve in from each tram leg, round the circle (each piece of it laid
-- once) and a curve out to each tram leg; the island is left whole. Poles
-- and wires over them are road/tram_poles.
--
--   local tj = require("road/tram_junction")
--   tj.prepare(net)        sets on each node: tram_legs, tram_corners = {}
--                          (road/junction fills it), tram_paths =
--                          {{points: {V3}, through: boolean, wire: boolean,
--                          arc: boolean}}, and at a roundabout tram_radius and
--                          tram_arcs = {{lo, hi}} (counter-clockwise angles of
--                          the circle the rails cover)
--   tj.carries(node, profile) -> boolean   rails to paint into its pavement
--   tj.floor(node, profile, pavement: {V2}, drawing) -> boolean
--       the pavement with the rails in it (and a roundabout's lane lines);
--       false when it has none to carry (the caller draws its plain floor)
local marks = require("road/marks")
local tram = require("road/tram")
local util = require("road/util")

local TAU = util.TAU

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

-- Ways round a roundabout, from road/lanes' circulate: a curve of 9 points
-- in, the circle, and a curve of 9 points out.
local CURVE = 9

-- Counter-clockwise arcs {lo, sweep} joined: {{lo, hi}}, lo in [0, TAU).
local function merge(arcs)
	local list = {}
	for _, a in arcs do
		table.insert(list, { a[1], a[1] + a[2] })
	end
	table.sort(list, function(x, y)
		return x[1] < y[1]
	end)
	local out = {}
	for _, it in list do
		local top = out[#out]
		if top and it[1] <= top[2] + 1e-3 then
			top[2] = math.max(top[2], it[2])
		else
			table.insert(out, { it[1], it[2] })
		end
	end
	-- The last may run on past a full turn over the first.
	local last = out[#out]
	while #out > 1 and last[2] >= out[1][1] + TAU - 1e-3 do
		last[2] = math.max(last[2], out[1][2] + TAU)
		table.remove(out, 1)
	end
	for _, it in out do
		if it[2] - it[1] >= TAU - 1e-3 then
			return { { 0, TAU } }
		end
	end
	return out
end

-- A roundabout's tram ways cut into curves in, curves out and the circle,
-- each laid once.
local function round(node, ways)
	local c = node.p
	local lane = (node.ring - node.island) / node.circles
	local radius = node.island + 0.5 * lane
	local function on_circle(v)
		return math.abs(math.sqrt((v[1] - c[1]) ^ 2 + (v[3] - c[2]) ^ 2) - radius) < 1e-3
	end
	local function angle(v)
		return math.atan2(v[3] - c[2], v[1] - c[1])
	end
	local function key(v)
		return `{math.round(v[1] * 100)},{math.round(v[3] * 100)}`
	end
	local seen = {}
	local function piece(points)
		local k = `{key(points[1])}:{key(points[#points])}`
		if not seen[k] then
			seen[k] = true
			table.insert(node.tram_paths, { points = straighten(points), through = false, wire = true, arc = false })
		end
	end
	local arcs = {}
	for _, points in ways do
		local n = #points
		local first, last = CURVE, n - CURVE + 1
		if n < 2 * CURVE or not on_circle(points[first]) or not on_circle(points[last]) then
			piece(points)
			continue
		end
		piece(table.move(points, 1, first, 1, {}))
		piece(table.move(points, last, n, 1, {}))
		-- Clockwise from where it joins the circle to where it leaves.
		local from, to = angle(points[first]), angle(points[last])
		local sweep = util.rem(from - to, TAU)
		if sweep > TAU - 1e-3 then
			sweep = 0
		end
		if sweep > 1e-3 then
			table.insert(arcs, { util.rem(to, TAU), sweep })
		end
	end
	node.tram_radius = radius
	node.tram_arcs = merge(arcs)
	for _, arc in node.tram_arcs do
		local lo, hi = arc[1], arc[2]
		local steps = math.max(math.ceil((hi - lo) / 0.15), 1)
		local points = {}
		for k = 0, steps do
			local t = lo + (hi - lo) * k / steps
			table.insert(points, { c[1] + math.cos(t) * radius, node.y, c[2] + math.sin(t) * radius })
		end
		table.insert(node.tram_paths, { points = points, through = false, wire = true, arc = true })
	end
end

function M.prepare(net)
	for _, id in net.order do
		local node = net.nodes[id]
		local n = 0
		for _, leg in node.legs do
			if tram.on(net.roads[leg.road].profile) then
				n += 1
			end
		end
		node.tram_legs = n
		node.tram_paths = {}
		node.tram_corners = {}
		node.tram_arcs = nil
		node.tram_radius = nil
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
	-- Each roundabout's tram ways, in lane order.
	local rings, ring_order = {}, {}
	for i, link in all do
		local node = net.nodes[link.on]
		if not link.tram or not node or node.tram_legs < 2 then
			continue
		end
		if node.control == "roundabout" and node.ring > 0 then
			if not rings[link.on] then
				rings[link.on] = {}
				table.insert(ring_order, link.on)
			end
			table.insert(rings[link.on], link.points)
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
		local through = link.turn == "through"
		table.insert(node.tram_paths, { points = straighten(points), through = through, wire = true, arc = false })
	end
	for _, id in ring_order do
		round(net.nodes[id], rings[id])
	end
end

function M.carries(node, profile)
	return node.tram_paths ~= nil and #node.tram_paths > 0 and marks.accepts(profile.asphalt)
end

-- A roundabout's dashed lines between its circles, as triangle marks.
local function ring_lines(node, profile)
	local out = {}
	if node.control ~= "roundabout" or node.circles < 2 or not profile.markings then
		return out
	end
	local lane = (node.ring - node.island) / node.circles
	local c = node.p
	for k = 1, node.circles - 1 do
		local r = node.island + k * lane
		-- Dashes 4 m long with 2 m gaps, each drawn in two pieces.
		local count = math.max(math.floor(TAU * r / 6), 1)
		local period = TAU / count
		for j = 0, count - 1 do
			local a0 = j * period
			for _, part in { { 0, 1 / 3 }, { 1 / 3, 2 / 3 } } do
				local t0, t1 = a0 + period * part[1], a0 + period * part[2]
				local function at(radius, t)
					return { c[1] + math.cos(t) * radius, c[2] + math.sin(t) * radius }
				end
				local p, q = at(r - 0.06, t0), at(r - 0.06, t1)
				local u, v = at(r + 0.06, t1), at(r + 0.06, t0)
				for _, tri in { { p, q, u }, { p, u, v } } do
					local m = marks.paint(profile.white, { 0, 0 }, { 0, 0 })
					m.kind = marks.TRIANGLE
					m.rect = { tri[1][1], tri[1][2], tri[2][1], tri[2][2] }
					m["repeat"] = { tri[3][1], tri[3][2], 0, 0 }
					table.insert(out, m)
				end
			end
		end
	end
	return out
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
	if not M.carries(node, profile) or #pavement < 3 then
		return false
	end
	local list = {}
	local function add(m)
		local r, q = m.rect, m["repeat"]
		table.insert(list, { mark = m, box = bounds({ r[1], r[3], q[1] }, { r[2], r[4], q[2] }) })
	end
	for _, m in ring_lines(node, profile) do
		add(m)
	end
	for _, path in node.tram_paths do
		for _, m in tram.rails_along(path.points) do
			add(m)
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

return M
