-- What a planting reads of the map round it (generators): what to keep clear
-- of, and the height of the ground a plant stands on. Nature knows no other
-- plugin's kinds: what to keep clear of comes from the merged
-- `keep_clear.json` and what plants stand on from `stand_on.json`, which the
-- plugins owning those kinds publish (docs/nature.md).
--
--   local site = require("plants/site")
--   site.defaults() -> {string}
--     the groups a planting avoids when its `avoid` is left out: every group
--     a keep_clear.json rule marked `default` names
--   local s = site.new(ctx, bounds, avoid, reach)
--     bounds  {x0, z0, x1, z1}, the planting's plan box
--     avoid   set of group names (keep_clear.json `group`s)
--     reach   the widest margin a plant will ask for
--   s.blocked(p, margin) -> boolean
--     whether plan point p lies within `margin` meters (plus the shape's own
--     `half`) of a line or point, or inside or that near an area, that a
--     keep_clear.json rule of an avoided group gives
--   s.height(p) -> number?
--     the top surface at p of what stand_on.json names (draped as declared),
--     else the terrain's, else nil
local vec = require("@std/vec")
local drape = require("@std/drape")
local data = require("data")
local rules = require("plants/rules")

local M = {}

-- Meters per grid cell obstacles are filed under.
local CELL = 12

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

-- A data file's entry for a kind as a list of rules (one object is one rule).
local function rule_list(entry)
	if type(entry) ~= "table" then
		return {}
	end
	if entry[1] == nil and next(entry) ~= nil then
		return { entry }
	end
	return entry
end

local function groups_of(rule)
	if type(rule.group) == "string" then
		return { rule.group }
	end
	return rule.group or {}
end

function M.defaults()
	local seen, out = {}, {}
	for _, entry in data("keep_clear.json") do
		for _, rule in rule_list(entry) do
			if rule.default then
				for _, g in groups_of(rule) do
					if not seen[g] then
						seen[g] = true
						out[#out + 1] = g
					end
				end
			end
		end
	end
	table.sort(out)
	return out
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

	-- Entities other fields link to (a line's ends), read once.
	local linked = {}
	local function link_point(id)
		if type(id) ~= "string" then
			return nil
		end
		if linked[id] == nil then
			local n = ctx.get(id)
			linked[id] = if n and not n.hidden and n.transform
				then { n.transform.translation[1], n.transform.translation[3] }
				else false
		end
		return linked[id] or nil
	end

	-- The plan line a rule's `line` gives: a field of local points, or
	-- {from, via, to, radius, spiral}: linked entities' positions at the
	-- ends, world points between, drawn as an alignment when a radius or
	-- spiral is named.
	local function line_of(rule, e, src)
		local spec = rule.line
		if type(spec) == "string" then
			local out = {}
			for i, p in rules.field(src, spec) or {} do
				out[i] = (plan_of(p, e.transform))
			end
			return out
		end
		local points = {}
		local a = spec.from and link_point(rules.field(src, spec.from))
		if a then
			points[#points + 1] = a
		end
		for _, v in (spec.via and rules.field(src, spec.via)) or {} do
			points[#points + 1] = { v[1], v[3] }
		end
		local b = spec.to and link_point(rules.field(src, spec.to))
		if b then
			points[#points + 1] = b
		end
		if #points < 2 then
			return points
		end
		-- Far lines are skipped before their curves are worked out (a
		-- curve stays near its control points' box).
		if not meets(box_of(points), bounds, reach + (rule.reach or 0)) then
			return {}
		end
		if spec.radius or spec.spiral then
			local radius = if spec.radius then rules.measure(src, spec.radius) else 0
			local spiral = if spec.spiral then rules.measure(src, spec.spiral) else 0
			local ok, axis = pcall(curve.new, points, radius, spiral)
			if ok and axis and #axis.stations >= 2 then
				local drawn = {}
				for _, st in axis.stations do
					drawn[#drawn + 1] = st.p
				end
				return drawn
			end
		end
		return points
	end

	local function shape(rule, e, src)
		local half = rules.measure(src, rule.half or 0)
		if rule.area then
			local ring = {}
			for i, p in rules.field(src, rule.area) or {} do
				ring[i] = (plan_of(p, e.transform))
			end
			if #ring >= 3 then
				file({ kind = "area", points = ring, half = half })
			end
		elseif rule.point then
			local t = e.transform and e.transform.translation or { 0, 0, 0 }
			local at = { t[1], t[3] }
			file({ kind = "segment", points = { at, at }, half = half })
		elseif rule.line then
			segments(line_of(rule, e, src), half)
		end
	end

	-- The keep_clear.json rules of the groups avoided, per kind.
	for kind, entry in data("keep_clear.json") do
		local chosen, grow = {}, 0
		for _, rule in rule_list(entry) do
			local groups = groups_of(rule)
			local on = #groups > 0
			for _, g in groups do
				on = on and avoid[g] == true
			end
			if on then
				chosen[#chosen + 1] = rule
				grow = math.max(grow, rule.reach or 0)
			end
		end
		if #chosen == 0 then
			continue
		end
		for _, e in near(kind, reach + grow) do
			if e.hidden then
				continue
			end
			for _, rule in chosen do
				if rule.each then
					for _, item in rules.field(e.kind, rule.each) or {} do
						if rules.matches(item, rule.when, rule.unless) then
							shape(rule, e, item)
						end
					end
				elseif rules.matches(e.kind, rule.when, rule.unless) then
					shape(rule, e, e.kind)
				end
			end
		end
	end

	-- What plants stand on (stand_on.json).
	local grounds = {}
	for kind, entry in data("stand_on.json") do
		for _, rule in rule_list(entry) do
			for _, e in near(kind, reach + 1) do
				if e.hidden or not rules.matches(e.kind, rule.when, rule.unless) then
					continue
				end
				local k = e.kind
				local ring, heights = {}, {}
				for i, p in rules.field(k, rule.outline or "outline") or {} do
					ring[i], heights[i] = plan_of(p, e.transform)
				end
				if #ring < 3 then
					continue
				end
				local box = box_of(ring)
				if not meets(box, bounds, 1) then
					continue
				end
				local holes = {}
				for _, hole in (rule.holes and rules.field(k, rule.holes)) or {} do
					local h = {}
					for i, p in hole do
						h[i] = (plan_of(p, e.transform))
					end
					if #h >= 3 then
						holes[#holes + 1] = h
					end
				end
				-- Draped only over a terrain, as its own generator drapes it.
				local draped = rule.drape ~= nil and rules.field(k, rule.drape) == true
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
					lift = rules.measure(k, rule.lift or 0),
					ease = rules.measure(k, rule.ease or 0),
				}
			end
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
			else
				local m = margin + (o.half or 0)
				if meets(o.box, { p[1], p[2], p[1], p[2] }, m) then
					if geo.inside(p, o.points) or to_ring(p, o.points) < m then
						return true
					end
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
