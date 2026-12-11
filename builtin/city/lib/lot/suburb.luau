-- The `suburb` district of `city_fill`: in a large block, curving streets
-- branch from the longest surrounding road and end in cul-de-sacs (road_nodes
-- with control `turnaround`), and detached houses face every street: round
-- the block's edge, along both sides of each cul-de-sac and round its bulb.
-- Streets are drawn with the `road` op; they and their end nodes join the
-- group, so filling again replaces them; the node where one met the outer
-- road goes then too, the outer road joined back into one (lib/lot/clear).
-- A small block gets houses round its edge only.
--   require("lot/suburb").layout(F, ring)    F: the helpers lib/ops/fill passes
local v = require("@std/vec")
local net = require("ops/net")
local plan = require("lot/plan")
local presets = require("road/presets")
local conform = require("ops/conform")

local M = {}

-- The turnaround's radius to the curb (road_node `bulb_radius` default), and
-- its sidewalk.
local BULB, WALK = 10, 2.5
-- Blocks of this many square meters get streets inside.
local LEAST = 9000
-- Meters between cul-de-sacs along a side, and a house row's depth.
local APART, ROW = 75, 24
local GRADE = 0.06

-- How far a ray from `o` along `d` runs before it leaves the ring.
local function reach(ring, o, d)
	local best = math.huge
	for i = 1, #ring do
		local a, b = ring[i], ring[i % #ring + 1]
		local e = v.sub(b, a)
		local denom = v.cross(d, e)
		if math.abs(denom) > 1e-9 then
			local q = v.sub(a, o)
			local t, u = v.cross(q, e) / denom, v.cross(q, d) / denom
			if t > 0 and u >= 0 and u <= 1 then
				best = math.min(best, t)
			end
		end
	end
	return best
end

-- The point and heading `s` meters along a plan polyline.
local function walk(points, s)
	for i = 1, #points - 1 do
		local a, b = points[i], points[i + 1]
		local side = v.length(v.sub(b, a))
		if s <= side or i == #points - 1 then
			local d = v.unit(v.sub(b, a))
			return v.add(a, v.scale(d, math.min(s, side))), d
		end
		s -= side
	end
	return points[1], { 1, 0 }
end

local function length(points)
	local total = 0
	for i = 1, #points - 1 do
		total += v.length(v.sub(points[i + 1], points[i]))
	end
	return total
end

local function turn(d, degrees)
	local a = math.rad(degrees)
	local c, s = math.cos(a), math.sin(a)
	return { d[1] * c - d[2] * s, d[1] * s + d[2] * c }
end

-- The street centre nearest a plan point, as [x, y, z].
local function street_at(p)
	local best, near = nil, nil
	for _, street in net.paths() do
		local d, _, q = geo.nearest(street.points, p)
		if near == nil or d < near then
			best, near = q, d
		end
	end
	return best
end

-- Where the cul-de-sacs go: their plan points, from the street centre to the
-- bulb, and where each enters the block.
local function plan_streets(ring)
	local out = {}
	if math.abs(geo.area(ring)) < LEAST then
		return out
	end
	local along, into = plan.grain(ring)
	local long = geo.longest(ring)
	local a, b = ring[long], ring[long % #ring + 1]
	local side = v.length(v.sub(b, a))
	local count = math.clamp(math.floor(side / APART), 1, 3)
	for k = 1, count do
		local t = (k - 0.5 + plan.range(-0.08, 0.08)) / count
		local edge = v.add(a, v.scale(v.sub(b, a), t))
		local across = reach(ring, v.add(edge, v.scale(into, 0.5)), into)
		local long_way = across - BULB - WALK - ROW
		local start = street_at(edge)
		-- Not so near a corner that the junctions crowd each other.
		local crowded = start ~= nil and net.node_near(start, 26) ~= nil
		if long_way >= 30 and across < math.huge and start and not crowded then
			local bend = plan.range(-1, 1) * math.min(8, long_way * 0.15)
			local p1 = v.add(edge, v.add(v.scale(into, long_way * 0.5), v.scale(along, bend)))
			local p2 = v.add(edge, v.add(v.scale(into, long_way), v.scale(along, bend * 1.6)))
			local q = { start[1], start[3] }
			out[#out + 1] = { start = start, points = { q, p1, p2 }, enter = v.dot(v.sub(edge, q), into) }
		end
	end
	return out
end

-- Draws a cul-de-sac with the `road` op and puts it in the group, its end a
-- turnaround.
local function draw(F, street)
	local y0 = street.start[2]
	local pts = street.points
	local run = length(pts)
	local function rise(p, s)
		local g = terrain.ground(p[1], p[2])
		if g == nil then
			return y0
		end
		return math.clamp(g, y0 - GRADE * s, y0 + GRADE * s)
	end
	local half = v.length(v.sub(pts[2], pts[1]))
	local y1, y2 = rise(pts[2], half), rise(pts[3], run)
	-- The road op names its pieces `<id>-N`, so skip IDs whose first piece
	-- is taken too. lot/clear finds the junctions by this prefix.
	local n = 1
	while map.has(`{F.id}-cul-{n}`) or map.has(`{F.id}-cul-{n}-1`) do
		n += 1
	end
	local id = `{F.id}-cul-{n}`
	local last = { pts[3][1], y2, pts[3][2] }
	map.shape({
		op = "road",
		id = id,
		preset = "street",
		profile = { parking = 0 },
		points = { street.start, { pts[2][1], y1, pts[2][2] }, last },
		radius = 25,
		spiral = 8,
	})
	local prefix = id .. "-"
	for _, e in map.list("road") do
		if string.sub(e.id, 1, #prefix) == prefix then
			map.patch(e.id, { group = F.id })
		end
	end
	local node = net.node_near(last, 3)
	if node then
		map.patch(node, { group = F.id, kind = { control = "turnaround" } })
	end
end

function M.layout(F, ring)
	local profile = presets.preset("street")
	profile.parking = 0
	local half = presets.width(profile) / 2 + profile.sidewalk
	local streets = plan_streets(ring)
	-- Ground kept clear for the streets and their bulbs.
	local clear = {}
	for _, street in streets do
		local pts = street.points
		for i = 1, #pts - 1 do
			clear[#clear + 1] = plan.band(pts[i], pts[i + 1], half + 0.3)
		end
		local last = pts[#pts]
		clear[#clear + 1] = plan.band(last, last, BULB + WALK + 1)
	end
	for _, street in streets do
		draw(F, street)
	end
	if #streets > 0 then
		F.refresh()
		if F.land and map.has(F.land) then
			conform({ terrain = F.land, margin = F.args.margin })
		end
	end
	-- The block's grass lies just under the new streets and is not sunk:
	-- it follows the levelled terrain beside them.
	local lift = if #streets > 0 then -0.05 else 0.08
	F.base(ring, "grass", 0, 0, { lift = lift, drape_lift = 0.05, sink = #streets == 0 })
	local taken = {}
	for _, quad in clear do
		taken[#taken + 1] = quad
	end
	local function house(lot)
		taken[#taken + 1] = lot.corners
		F.house(lot)
	end
	for _, lot in plan.lots(ring, "suburb", clear, F.height) do
		house(lot)
	end
	for _, street in streets do
		local pts = street.points
		local total = length(pts)
		local stop = total - (BULB + WALK)
		for _, sign in { 1, -1 } do
			local s = street.enter + 1
			while s < stop do
				local width = plan.range(13, 18)
				local placed = false
				if s + width <= stop then
					local p = walk(pts, s)
					local _, d = walk(pts, s + width / 2)
					local into = v.scale(v.right(d), sign)
					local along = v.scale(d, sign)
					local start = if sign == 1 then p else v.add(p, v.scale(d, width))
					local front = v.add(start, v.scale(into, half + 0.5))
					for _, deep in { ROW, ROW * 0.75, ROW * 0.6 } do
						local function point(x, y)
							return v.add(front, v.add(v.scale(along, x), v.scale(into, y)))
						end
						local corners = { point(0, 0), point(width, 0), point(width, deep), point(0, deep) }
						if plan.fits(ring, corners, taken) then
							house({ corners = corners, along = along, into = into, width = width, depth = deep })
							placed = true
							break
						end
					end
				end
				s += if placed then width else 3
			end
		end
		-- Round the bulb, facing its middle.
		local last = pts[#pts]
		local ahead = v.unit(v.sub(last, pts[#pts - 1]))
		for _, degrees in { -110, -55, 0, 55, 110 } do
			local into = turn(ahead, degrees)
			local along = { into[2], -into[1] }
			local width = 13
			local front = v.sub(v.add(last, v.scale(into, BULB + WALK + 0.5)), v.scale(along, width / 2))
			for _, deep in { ROW, ROW * 0.75 } do
				local function point(x, y)
					return v.add(front, v.add(v.scale(along, x), v.scale(into, y)))
				end
				local corners = { point(0, 0), point(width, 0), point(width, deep), point(0, deep) }
				if plan.fits(ring, corners, taken) then
					house({ corners = corners, along = along, into = into, width = width, depth = deep })
					break
				end
			end
		end
	end
end

return M
