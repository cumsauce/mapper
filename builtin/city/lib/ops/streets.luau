-- Street networks laid out by a field (the `road_streets` op and the roads of
-- `city_streets`): `geo.streamlines` traces evenly spaced lines through
-- blended grid, radial and along-a-line elements, the terrain's contours and
-- noise; this grades them over the land and draws them as one network.
--
-- Heights are set where lines cross: each is the terrain's (averaged nearby)
-- and then eased so no stretch between two crossings is steeper than
-- `max_grade`, as `ops/grid` does, so every crossing is a level intersection.
--   local streets = require("ops/streets")
--   streets.spec(args)        -> StreamSpec   what geo.streamlines is given
--   streets.layout(args)      -> lines, crossings, heights
--   streets.roads(args)       -> lines        draws them: level 1 `main_preset`, finer `preset`
--   streets.split(args)       -> count        crosses blocks over `max_block` m² with a street
local net = require("ops/net")
local presets = require("road/presets")

local M = {}

local EASE = 0.55

-- The plan ring of the area: `area`, or a square of `size` round `center`.
local function bounds(args)
	if args.area then
		return args.area
	end
	local c = args.center or { 0, 0 }
	local s = args.size or { 600, 600 }
	if type(s) == "number" then
		s = { s, s }
	end
	local hx, hz = s[1] / 2, s[2] / 2
	return { { c[1] - hx, c[2] - hz }, { c[1] + hx, c[2] - hz }, { c[1] + hx, c[2] + hz }, { c[1] - hx, c[2] + hz } }
end
M.bounds = bounds

local function box(ring)
	local lo, hi = { math.huge, math.huge }, { -math.huge, -math.huge }
	for _, p in ring do
		lo = { math.min(lo[1], p[1]), math.min(lo[2], p[2]) }
		hi = { math.max(hi[1], p[1]), math.max(hi[2], p[2]) }
	end
	return lo, hi
end

-- The rings of water grounds, in world plan coordinates.
local function waters()
	local out = {}
	for _, e in map.list("ground") do
		if e.kind.surface == "water" then
			local ring = {}
			for i, p in e.kind.outline do
				local w = geo.transform(p, e.transform)
				ring[i] = { w[1], w[3] }
			end
			out[#out + 1] = ring
		end
	end
	return out
end

function M.spec(args)
	local ring = bounds(args)
	local elements = {}
	for _, e in args.elements or { { kind = "grid", angle = args.angle or 0 } } do
		elements[#elements + 1] = e
	end
	local avoid = {}
	for _, r in args.avoid or {} do
		avoid[#avoid + 1] = r
	end
	if args.water ~= false then
		for _, r in waters() do
			avoid[#avoid + 1] = r
			-- Streets run along the shore near it.
			local line = table.clone(r)
			line[#line + 1] = r[1]
			elements[#elements + 1] = { kind = "along", line = line, decay = args.shore_reach or 60, weight = 2 }
		end
	end
	local spec = {
		bounds = ring,
		avoid = net.list(avoid),
		elements = net.list(elements),
		noise = args.noise,
		levels = args.levels or { { spacing = 150 }, { spacing = 75 } },
		seeds = args.seeds,
		lookahead = args.lookahead,
		min_length = args.min_length,
		stub = args.stub,
		min_gap = args.min_gap or 40,
		simplify = args.simplify or 2,
	}
	-- Streets follow the contours, more so on steeper ground.
	local follow = args.follow or 10
	if args.terrain and follow > 0 then
		local lo, hi = box(ring)
		local spacing = 8
		lo = { lo[1] - 16, lo[2] - 16 }
		local width = math.floor((hi[1] + 16 - lo[1]) / spacing) + 1
		local depth = math.floor((hi[2] + 16 - lo[2]) / spacing) + 1
		local ok, values = pcall(terrain.samples, args.terrain, lo, spacing, width, depth)
		if ok then
			spec.heights = { origin = lo, spacing = spacing, width = width, depth = depth, values = values, weight = follow }
		end
	end
	return spec
end

-- Heights at every crossing and line end, eased under the grade along lines.
function M.layout(args)
	local out = geo.streamlines(M.spec(args))
	local lines, crossings = out.lines, out.crossings
	-- Stops along each line: {s, node}; nodes are crossings then ends.
	local stops, nodes = {}, {}
	for n in lines do
		stops[n] = {}
	end
	for k, c in crossings do
		nodes[k] = { at = c.at }
		table.insert(stops[c.a], { s = c.along_a, node = k })
		table.insert(stops[c.b], { s = c.along_b, node = k })
	end
	for n, line in lines do
		local total = 0
		for i = 1, #line.points - 1 do
			total += geo.length(line.points[i], line.points[i + 1])
		end
		line.length = total
		for _, e in { { 0, line.points[1] }, { total, line.points[#line.points] } } do
			local close = false
			for _, s in stops[n] do
				if math.abs(s.s - e[1]) < 1 then
					close = true
				end
			end
			if not close then
				nodes[#nodes + 1] = { at = e[2] }
				table.insert(stops[n], { s = e[1], node = #nodes })
			end
		end
		table.sort(stops[n], function(a, b)
			return a.s < b.s
		end)
	end
	local base = args.height or 0
	local reach = (args.levels and args.levels[#args.levels].spacing or 75) * 0.3
	for _, node in nodes do
		local y = base
		if args.terrain then
			local total, count = 0, 0
			for dx = -reach, reach, 8 do
				for dz = -reach, reach, 8 do
					local g = terrain.ground(node.at[1] + dx, node.at[2] + dz)
					if g then
						total += g
						count += 1
					end
				end
			end
			if count > 0 then
				y = total / count
			end
		end
		node.y = y
	end
	local grade = (args.max_grade or 0.07) * EASE
	local passes = 0
	for _ = 1, 5000 do
		passes += 1
		local moved = false
		for n in lines do
			local list = stops[n]
			for i = 1, #list - 1 do
				local a, b = nodes[list[i].node], nodes[list[i + 1].node]
				local run = list[i + 1].s - list[i].s
				local rise = b.y - a.y
				local excess = math.abs(rise) - grade * run
				if excess > 0.01 then
					local sign = if rise > 0 then 1 else -1
					a.y += sign * excess / 2
					b.y -= sign * excess / 2
					moved = true
				end
			end
		end
		if not moved then
			break
		end
	end
	M.passes = passes
	return lines, crossings, nodes, stops
end

local function profile_of(args, name)
	local profile = presets.preset(name) or net.fail(`no road preset \`{name}\``)
	for key, value in args.profile or {} do
		profile[key] = value
	end
	return presets.profile(profile)
end

-- The line's points as [x, y, z], with each crossing on it a point and the
-- heights between stops interpolated by distance. Shape points nearer than
-- `space` meters to a kept point or a crossing are left out, so the curve
-- at each bend has room.
local function graded(line, list, nodes, space)
	-- Every point with how far along it is; crossings are pinned.
	local all = {}
	local s, pending = 0, 1
	for i, p in line.points do
		if i > 1 then
			local l = geo.length(line.points[i - 1], p)
			while pending <= #list and list[pending].s < s + l do
				local stop = list[pending]
				if stop.s > s then
					all[#all + 1] = { p = nodes[stop.node].at, s = stop.s, pin = true }
				end
				pending += 1
			end
			s += l
		end
		all[#all + 1] = { p = p, s = s, pin = i == 1 or i == #line.points }
	end
	local kept = {}
	for i, q in all do
		local last = kept[#kept]
		if q.pin then
			if last and not last.pin and q.s - last.s < space then
				kept[#kept] = nil
				last = kept[#kept]
			end
			if not last or q.s - last.s > 0.5 then
				kept[#kept + 1] = q
			end
		elseif not last or q.s - last.s >= space then
			-- And clear of the next pin.
			local clear = true
			for j = i + 1, #all do
				if all[j].pin then
					clear = all[j].s - q.s >= space
					break
				end
			end
			if clear then
				kept[#kept + 1] = q
			end
		end
	end
	local k = 1
	local function height(at)
		while k < #list - 1 and list[k + 1].s < at do
			k += 1
		end
		local a, b = list[k], list[math.min(k + 1, #list)]
		local ya, yb = nodes[a.node].y, nodes[b.node].y
		if b.s - a.s < 0.01 then
			return ya
		end
		local t = math.clamp((at - a.s) / (b.s - a.s), 0, 1)
		return ya + (yb - ya) * t
	end
	local out = {}
	for _, q in kept do
		out[#out + 1] = { q.p[1], height(q.s), q.p[2] }
	end
	return out
end
M.graded = graded

function M.roads(args)
	if args.id == nil or args.id == "" then
		net.fail("streets need an id")
	end
	local lines, _, nodes, stops = M.layout(args)
	if #lines == 0 then
		net.fail("the field gave no streets that cross; widen the area or the spacing")
	end
	local grade = args.max_grade or 0.07
	local street = args.preset or "street"
	local main = args.main_preset or "avenue"
	-- Main streets first, so finer ones meet them.
	local order = {}
	for n in lines do
		order[#order + 1] = n
	end
	table.sort(order, function(a, b)
		return lines[a].level < lines[b].level or (lines[a].level == lines[b].level and a < b)
	end)
	for _, n in order do
		local line = lines[n]
		local points = graded(line, stops[n], nodes, args.bend_spacing or 18)
		local most = args.radius or 20
		local share = (args.spiral or 8) / most
		local radius = net.fitting(points, most, share)
		net.draw({
			id = `{args.id}-s{n}`,
			points = points,
			profile = profile_of(args, if line.level == 1 then main else street),
			radius = radius,
			spiral = share * radius,
			snap = 3,
			drape = false,
			max_grade = grade,
		})
	end
	return lines
end

-- A block's centre and its principal axis (the way it is longest), from its
-- outline weighted by edge length.
local function axis(ring)
	local cx, cz, total = 0, 0, 0
	for i, p in ring do
		local q = ring[i % #ring + 1]
		local l = geo.length(p, q)
		cx += (p[1] + q[1]) / 2 * l
		cz += (p[2] + q[2]) / 2 * l
		total += l
	end
	cx, cz = cx / total, cz / total
	local xx, xz, zz = 0, 0, 0
	for i, p in ring do
		local q = ring[i % #ring + 1]
		local l = geo.length(p, q)
		local dx, dz = (p[1] + q[1]) / 2 - cx, (p[2] + q[2]) / 2 - cz
		xx += dx * dx * l
		xz += dx * dz * l
		zz += dz * dz * l
	end
	local angle = 0.5 * math.atan2(2 * xz, xx - zz)
	return { cx, cz }, { math.cos(angle), math.sin(angle) }
end

-- The first road centre line a ray from `from` along `dir` meets within
-- `reach`: the point [x, y, z], or nil.
local function cast(paths, from, dir, reach)
	local to = { from[1] + dir[1] * reach, from[2] + dir[2] * reach }
	local best, at = math.huge, nil
	for _, path in paths do
		local p = path.points
		for i = 1, #p - 1 do
			local t, u = net.crossing(from, to, { p[i][1], p[i][3] }, { p[i + 1][1], p[i + 1][3] })
			if t and t < best then
				best = t
				at = net.lerp3(p[i], p[i + 1], u)
			end
		end
	end
	return at
end

-- Crosses every block larger than `max_block` m² with a street across its
-- long way, near its middle and clear of the intersections round it, until
-- none is larger: blocks of the size a town is built in.
function M.split(args)
	local finest = (args.levels and args.levels[#args.levels].spacing) or 75
	local most = args.max_block or 1.4 * finest * finest
	local gap = args.min_gap or 40
	local made, tried = 0, {}
	for _ = 1, 80 do
		local big = nil
		for _, block in net.blocks() do
			local key = `{math.floor(block.area_m2)}`
			if block.area_m2 > most and not tried[key] and (big == nil or block.area_m2 > big.area_m2) then
				big = block
			end
		end
		if big == nil then
			break
		end
		tried[`{math.floor(big.area_m2)}`] = true
		local middle, long = axis(big.corners)
		local across = { -long[2], long[1] }
		local paths = net.paths()
		local extent = 0
		for _, p in big.corners do
			extent = math.max(extent, math.abs((p[1] - middle[1]) * long[1] + (p[2] - middle[2]) * long[2]))
		end
		for _, share in { 0, 0.12, -0.12, 0.25, -0.25 } do
			local from = { middle[1] + long[1] * extent * share, middle[2] + long[2] * extent * share }
			if geo.inside(from, big.corners) then
				local a = cast(paths, from, across, 400)
				local b = cast(paths, from, { -across[1], -across[2] }, 400)
				if a and b and not net.node_near(a, gap * 0.7) and not net.node_near(b, gap * 0.7) then
					local points = { a }
					local run = geo.length({ a[1], a[3] }, { b[1], b[3] })
					local steps = math.max(1, math.floor(run / 30))
					for k = 1, steps - 1 do
						local p = net.lerp3(a, b, k / steps)
						points[#points + 1] = { p[1], (args.terrain and terrain.ground(p[1], p[3])) or p[2], p[3] }
					end
					points[#points + 1] = b
					made += 1
					net.draw({
						id = `{args.id}-x{made}`,
						points = points,
						profile = profile_of(args, args.preset or "street"),
						radius = 20,
						spiral = 8,
						snap = 3,
						drape = false,
						max_grade = args.max_grade or 0.07,
					})
					break
				end
			end
		end
	end
	return made
end

return M
