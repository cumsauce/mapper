-- What a planting reads of the map round it (generators): what to keep clear
-- of, and the height of the ground a plant stands on.
--
--   local site = require("plants/site")
--   local s = site.new(ctx, bounds, avoid, reach)
--     bounds  {x0, z0, x1, z1}, the planting's plan box
--     avoid   set of "roads", "buildings", "walks", "water", "parking", "paved"
--     reach   the widest margin a plant will ask for
--   s.blocked(p, margin) -> boolean
--     whether plan point p lies within `margin` meters of a road (its
--     carriageway and sidewalks, or a turnaround's bulb), inside or within
--     `margin` of a building's footprint or a water, parking or paved ground,
--     or of a ground's walk
--   s.height(p) -> number?
--     the top ground's surface at p (draped as the ground generator drapes
--     it), else the terrain's, else nil
local vec = require("vec")
local presets = require("road/presets")
local drape = require("lot/drape")

local M = {}

-- Meters per grid cell obstacles are filed under.
local CELL = 12
local PAVED = { paving = true, asphalt = true, parking = true, gravel = true, plaza = true }

local function box_of(points)
	local b = { math.huge, math.huge, -math.huge, -math.huge }
	for _, p in points do
		b[1] = math.min(b[1], p[1])
		b[2] = math.min(b[2], p[2])
		b[3] = math.max(b[3], p[1])
		b[4] = math.max(b[4], p[2])
	end
	return b
end

local function meets(a, b, grow)
	return a[1] - grow <= b[3] and a[3] + grow >= b[1] and a[2] - grow <= b[4] and a[4] + grow >= b[2]
end

-- Plan distance from p to the segment a-b.
local function to_segment(p, a, b)
	local ab = vec.sub(b, a)
	local l2 = vec.dot(ab, ab)
	local t = 0
	if l2 > 1e-12 then
		t = math.clamp(vec.dot(vec.sub(p, a), ab) / l2, 0, 1)
	end
	return vec.length(vec.sub(p, vec.add(a, vec.scale(ab, t))))
end

local function to_ring(p, ring)
	local best = math.huge
	for i = 1, #ring do
		best = math.min(best, to_segment(p, ring[i], ring[i % #ring + 1]))
	end
	return best
end

local function plan_of(p, transform)
	local w = geo.transform({ p[1], if #p >= 3 then p[2] else 0, if #p >= 3 then p[3] else p[2] }, transform)
	return { w[1], w[3] }, w[2]
end

function M.new(ctx, bounds, avoid, reach)
	local grid = {}
	-- Only what stands round the planting is read (ctx.near), so a change
	-- far off leaves its cached build alone.
	local function near(kind, grow)
		return ctx.near(kind, { bounds[1] - grow, bounds[2] - grow, bounds[3] + grow, bounds[4] + grow })
	end
	local function file(o)
		o.box = o.box or box_of(o.points)
		local b = o.box
		local grow = (o.half or 0) + reach
		if not meets(b, bounds, grow) then
			return
		end
		local x0 = math.floor((math.max(b[1] - grow, bounds[1] - reach)) / CELL)
		local x1 = math.floor((math.min(b[3] + grow, bounds[3] + reach)) / CELL)
		local z0 = math.floor((math.max(b[2] - grow, bounds[2] - reach)) / CELL)
		local z1 = math.floor((math.min(b[4] + grow, bounds[4] + reach)) / CELL)
		for i = x0, x1 do
			for j = z0, z1 do
				local key = `{i} {j}`
				grid[key] = grid[key] or {}
				table.insert(grid[key], o)
			end
		end
	end
	local function segments(points, half)
		for i = 1, #points - 1 do
			file({ kind = "segment", points = { points[i], points[i + 1] }, half = half })
		end
	end

	if avoid.roads then
		local nodes = {}
		-- A road's bounds take in its end nodes (its kind's `links`), so
		-- ctx.near finds the roads round the planting; a curve stays near
		-- its control points' box, and a road is at most 80 m wide.
		local function node(id)
			if nodes[id] == nil then
				local n = ctx.get(id)
				nodes[id] = if n and not n.hidden
					then { p = { n.transform.translation[1], n.transform.translation[3] }, entity = n }
					else false
			end
			return nodes[id] or nil
		end
		for _, e in near("road", reach + 80) do
			local k = e.kind
			if e.hidden then
				continue
			end
			local points = {}
			local a, b = node(k.from or ""), node(k.to or "")
			if a then
				points[#points + 1] = a.p
			end
			for _, v in k.via or {} do
				points[#points + 1] = { v[1], v[3] }
			end
			if b then
				points[#points + 1] = b.p
			end
			if #points < 2 then
				continue
			end
			-- Far roads are skipped before their profiles and curves are
			-- worked out (a curve stays near its control points' box).
			if not meets(box_of(points), bounds, reach + 80) then
				continue
			end
			local profile = presets.profile(k.profile)
			local half = presets.width(profile) / 2 + (profile.sidewalk or 0)
			-- The alignment the road is drawn along, else its straight points.
			local ok, axis = pcall(curve.new, points, k.radius or 0, k.spiral or 0)
			local line = points
			if ok and axis and #axis.stations >= 2 then
				line = {}
				for _, st in axis.stations do
					line[#line + 1] = st.p
				end
			end
			segments(line, half)
		end
		-- A turnaround's bulb: its radius to the curb, and a sidewalk.
		for _, n in near("road_node", reach + 40) do
			if not n.hidden and n.kind.control == "turnaround" then
				local at = { n.transform.translation[1], n.transform.translation[3] }
				local r = (n.kind.bulb_radius or 10) + 3
				file({ kind = "segment", points = { at, at }, half = r })
			end
		end
	end
	if avoid.buildings then
		for _, e in near("building", reach) do
			if not e.hidden and e.kind.footprint then
				local ring = {}
				for i, p in e.kind.footprint do
					ring[i] = (plan_of(p, e.transform))
				end
				file({ kind = "area", points = ring })
			end
		end
	end
	local grounds = {}
	for _, e in near("ground", reach + 1) do
		if e.hidden then
			continue
		end
		local k = e.kind
		local surface = k.surface or "paving"
		local ring, heights = {}, {}
		for i, p in k.outline or {} do
			ring[i], heights[i] = plan_of(p, e.transform)
		end
		if #ring < 3 then
			continue
		end
		local box = box_of(ring)
		if (avoid.water and surface == "water")
			or (avoid.parking and surface == "parking")
			or (avoid.paved and PAVED[surface])
		then
			file({ kind = "area", points = ring, box = box })
		end
		if avoid.walks then
			for _, w in k.walks or {} do
				if w.kind ~= "aisle" or avoid.parking then
					local line = {}
					for i, p in w.points do
						line[i] = (plan_of(p, e.transform))
					end
					segments(line, (w.width or 2) / 2)
				end
			end
		end
		if surface ~= "water" and meets(box, bounds, 1) then
			local holes = {}
			for _, hole in k.holes or {} do
				local h = {}
				for i, p in hole do
					h[i] = (plan_of(p, e.transform))
				end
				if #h >= 3 then
					holes[#holes + 1] = h
				end
			end
			-- Draped only over a terrain, as the ground generator does.
			local draped = k.drape == true
			if draped then
				draped = false
				for _, p in ring do
					if terrain.ground(p[1], p[2]) ~= nil then
						draped = true
						break
					end
				end
			end
			grounds[#grounds + 1] = {
				ring = ring,
				heights = heights,
				holes = holes,
				box = box,
				draped = draped,
				lift = k.lift or 0.1,
				ease = k.ease or 3,
			}
		end
	end

	local s = {}
	function s.blocked(p, margin)
		local list = grid[`{math.floor(p[1] / CELL)} {math.floor(p[2] / CELL)}`]
		if not list then
			return false
		end
		for _, o in list do
			if o.kind == "segment" then
				if to_segment(p, o.points[1], o.points[2]) < o.half + margin then
					return true
				end
			elseif meets(o.box, { p[1], p[2], p[1], p[2] }, margin) then
				if geo.inside(p, o.points) or to_ring(p, o.points) < margin then
					return true
				end
			end
		end
		return false
	end
	function s.height(p)
		local best = nil
		for _, g in grounds do
			if not meets(g.box, { p[1], p[2], p[1], p[2] }, 0) or not geo.inside(p, g.ring) then
				continue
			end
			local open = false
			for _, hole in g.holes do
				if geo.inside(p, hole) then
					open = true
					break
				end
			end
			if open then
				continue
			end
			local h
			if g.draped then
				h = drape.height(g.ring, g.heights, g.lift, g.ease, p, nil)
			else
				h = drape.spanned(g.ring, g.heights, p)
			end
			if best == nil or h > best then
				best = h
			end
		end
		if best ~= nil then
			return best
		end
		return terrain.ground(p[1], p[2])
	end
	return s
end

return M
