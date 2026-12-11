-- Generator for the `jetty` kind: a wooden pier on piles along a polyline of
-- local [x, z] points from the shore out over the water, its deck top at the
-- local height `deck`, with finger piers off it (a marina). The deck is laid
-- in one-meter bays and the piles stand in rows every `spacing` meters,
-- down to the terrain or `depth` meters under the deck: a bay and a pile are
-- each drawn once as a piece (`city/jetty/bay`, `city/jetty/pile`) and
-- placed, scaled to fit, so export stores them once. Walks on it are its
-- ground's (city_fill puts them in the promenade's `walks` with a `deck`).
local vec = require("@std/vec")

local PLANK = "#8a6a48"
local TIMBER = "#5e4630"
local PILE = "#4a3b2c"
-- Meters of deck under its top, and of stringers under that.
local DECK, STRINGER = 0.06, 0.2
-- Meters a pile goes into the bed.
local SINK = 0.6

-- A box from `lo` to `hi` (piece coordinates), all six sides.
local function box(d, color, lo, hi)
	local ring = { { lo[1], lo[3] }, { hi[1], lo[3] }, { hi[1], hi[3] }, { lo[1], hi[3] } }
	local middle = { (lo[1] + hi[1]) / 2, (lo[3] + hi[3]) / 2 }
	for i = 1, 4 do
		local a, b = ring[i], ring[i % 4 + 1]
		local out = vec.sub(vec.scale(vec.add(a, b), 0.5), middle)
		d:wall(color, a, b, lo[2], hi[2], out)
	end
	d:floor(color, ring, hi[2])
	local under = { ring[4], ring[3], ring[2], ring[1] }
	d:quad(color, {
		{ under[1][1], lo[2], under[1][2] },
		{ under[2][1], lo[2], under[2][2] },
		{ under[3][1], lo[2], under[3][2] },
		{ under[4][1], lo[2], under[4][2] },
	}, { 0, -1, 0 })
end

-- One meter of deck one meter wide: planks across it with gaps between,
-- on two stringers; its top at the origin, running from z 0 to 1, x ±0.5.
local function bay(d)
	local planks = 5
	for k = 0, planks - 1 do
		local z0 = k / planks + 0.01
		box(d, PLANK, { -0.5, -DECK, z0 }, { 0.5, 0, z0 + 1 / planks - 0.02 })
	end
	for _, x in { -0.42, 0.42 } do
		box(d, TIMBER, { x - 0.04, -DECK - STRINGER, 0 }, { x + 0.04, -DECK, 1 })
	end
end

-- A pile one meter long, its top at the origin.
local function pile(d)
	box(d, PILE, { -0.13, -1, -0.13 }, { 0.13, 0, 0.13 })
end

local function build(ctx, e)
	if e.hidden then
		return
	end
	local k = e.kind
	local points = k.points or {}
	if #points < 2 then
		return
	end
	local width = k.width or 2.4
	local deck = k.deck or 0.6
	local spacing = k.spacing or 3
	local depth = k.depth or 4
	local placed = 0
	local built = {}
	local function piece(name, draw_it)
		if not built[name] then
			built[name] = true
			local d = draw.new()
			draw_it(d)
			d:piece(name)
		end
	end
	piece("city/jetty/bay", bay)
	piece("city/jetty/pile", pile)
	local function world(q, y)
		return geo.transform({ q[1], y, q[2] }, e.transform)
	end
	-- Placed with +Z along `dir` (a plan direction in the entity's frame).
	local function put(name, q, y, dir, scale)
		local at = world(q, y)
		local ahead = world(vec.add(q, dir), y)
		local turn = math.atan2(ahead[1] - at[1], ahead[3] - at[3])
		placed += 1
		ctx.out.place({
			id = `{e.id}#jetty{placed}`,
			piece = name,
			transform = { translation = at, rotation = { 0, turn, 0 }, scale = scale },
			group = e.group,
		})
	end
	local function piles_at(q, dir, wide)
		local across = vec.right(dir)
		for _, side in { -1, 1 } do
			local p = vec.add(q, vec.scale(across, side * (wide / 2 - 0.15)))
			local top = deck - DECK - STRINGER
			local w = world(p, top)
			local ground = terrain.ground(w[1], w[3])
			local bottom = if ground then ground - SINK else w[2] - depth
			local long = top - bottom
			if long > 0.05 and placed < 4000 then
				put("city/jetty/pile", p, top, dir, { 1, long, 1 })
			end
		end
	end
	-- A straight run of deck from `a` to `b`, `wide` meters, its piles.
	local function run(a, b, wide, first_row)
		local ab = vec.sub(b, a)
		local long = vec.length(ab)
		if long < 0.05 then
			return
		end
		local dir = vec.unit(ab)
		local bays = math.max(1, math.ceil(long))
		for i = 0, bays - 1 do
			if placed < 4000 then
				put("city/jetty/bay", vec.add(a, vec.scale(ab, i / bays)), deck, dir, { wide, 1, long / bays })
			end
		end
		local rows = math.max(1, math.ceil(long / spacing))
		for i = if first_row then 0 else 1, rows do
			piles_at(vec.add(a, vec.scale(ab, i / rows)), dir, wide)
		end
	end
	for i = 1, #points - 1 do
		run(points[i], points[i + 1], width, i == 1)
	end
	-- Finger piers: off the side of the jetty `at` meters along it.
	for _, f in k.fingers or {} do
		local s = f.at or 0
		local q, dir = nil, nil
		for i = 1, #points - 1 do
			local a, b = points[i], points[i + 1]
			local side = vec.length(vec.sub(b, a))
			if s <= side or i == #points - 1 then
				dir = vec.unit(vec.sub(b, a))
				q = vec.add(a, vec.scale(dir, math.clamp(s, 0, side)))
				break
			end
			s -= side
		end
		if q and dir then
			local sides = if f.side == "left" then { -1 } elseif f.side == "right" then { 1 } else { -1, 1 }
			for _, sign in sides do
				local out = vec.scale(vec.right(dir), sign)
				local from = vec.add(q, vec.scale(out, width / 2))
				run(from, vec.add(from, vec.scale(out, f.length or 8)), f.width or 1.2, false)
			end
		end
	end
end

return function(ctx)
	for _, e in ipairs(ctx.entities("jetty")) do
		build(ctx, e)
	end
end
