-- Waterfront shores besides quays: beaches and grass banks shelving into the
-- water, chosen by the fill or by a water ground, and jetties (a marina's
-- with finger piers) reaching out on piles, walked from the promenade.
local places = require("test/places")
local net = require("ops/net")

local IDENTITY = { translation = { 0, 0, 0 }, rotation = { 0, 0, 0 }, scale = { 1, 1, 1 } }

-- Water a meter down beyond z = 20, across the block's top and past it.
local STRAIGHT = { { -90, -1, 20 }, { 90, -1, 20 }, { 90, -1, 75 }, { -90, -1, 75 } }

-- Group `d`'s entities of a kind's type.
local function made(kind)
	local out = {}
	for _, e in map.list(kind) do
		if e.group == "d" then
			table.insert(out, e)
		end
	end
	return out
end

-- Group `d`'s ground items of these kinds.
local function items(kinds)
	local out = {}
	for _, e in made("ground") do
		for _, item in e.kind.items or {} do
			if kinds[item.kind] then
				table.insert(out, item)
			end
		end
	end
	return out
end

local function surfaced(surface)
	local out = {}
	for _, e in made("ground") do
		if e.kind.surface == surface then
			table.insert(out, e)
		end
	end
	return out
end

-- The lowest and highest outline heights of some grounds.
local function heights(grounds)
	local low, high = math.huge, -math.huge
	for _, e in grounds do
		for _, p in e.kind.outline do
			low, high = math.min(low, p[2]), math.max(high, p[2])
		end
	end
	return low, high
end

-- The block holding the origin, as a plan ring.
local function block()
	for _, b in net.blocks() do
		if geo.inside({ 0, 0 }, b.corners) then
			return b.corners
		end
	end
	error("no block round the origin")
end

-- Whether a plan point is in the ring or within 5 cm of its outline.
local function within(ring, p)
	return geo.inside(p, ring) or places.to_ring(p, ring) < 0.05
end

-- The pieces of the walk graph: a root per segment end, joined where ends
-- meet within 5 cm.
local function walk_pieces(walks)
	local ends, parent = {}, {}
	local function find(i)
		while parent[i] ~= i do
			parent[i] = parent[parent[i]]
			i = parent[i]
		end
		return i
	end
	local function index(p)
		for i, q in ends do
			if (p[1] - q[1]) ^ 2 + (p[2] - q[2]) ^ 2 + (p[3] - q[3]) ^ 2 < 0.05 * 0.05 then
				return i
			end
		end
		table.insert(ends, p)
		table.insert(parent, #ends)
		return #ends
	end
	local at = {}
	for k, w in walks do
		local a, b = index(w.a), index(w.b)
		parent[find(a)] = find(b)
		at[k] = a
	end
	return function(k)
		return find(at[k])
	end
end

-- A waterfront beside the straight water with jetties, `extra` fields more.
local function harbour(extra)
	places.block(50)
	places.water("water", STRAIGHT)
	local args = { jetties = 30 }
	for k, x in extra or {} do
		args[k] = x
	end
	places.fill("waterfront", args)
end

return {
	a_beach_shore_has_no_quay_and_its_sand_shelves_under_the_water = function()
		places.block(50)
		places.water("water", { { -90, -1, 30 }, { 0, -1, 12 }, { 90, -1, 30 }, { 90, -1, 75 }, { -90, -1, 75 } })
		places.fill("waterfront", { shore = "beach" })
		local walls = items({ quay = true, railing = true, bollard = true })
		assert(#walls == 0, `{#walls} quay, railing and bollard items on a beach`)
		local sand = surfaced("sand")
		assert(#sand >= 1, "no sand")
		local low, high = heights(sand)
		-- From the promenade's edge, over the water (a meter down) ...
		assert(high > -0.5, `the beach's top is at {high}`)
		-- ... to a meter and a half under it.
		assert(low < -2.2, `the beach only reaches {low}`)
		-- The promenade's walk still runs along it.
		local promenades = 0
		for _, e in made("ground") do
			for _, w in e.kind.walks or {} do
				if w.kind == "promenade" then
					promenades += 1
				end
			end
		end
		assert(promenades >= 1, "no promenade walk")
		places.evaluates()
	end,

	the_default_shore_is_a_quay = function()
		places.bent_waterfront()
		assert(#items({ quay = true }) >= 2, "no quay")
		assert(#surfaced("sand") == 0, "sand on a quay shore")
		assert(#made("jetty") == 0, "jetties without asking")
	end,

	a_water_ground_sets_its_own_shore = function()
		places.block(50)
		map.put({
			id = "water",
			name = "water",
			revision = 0,
			transform = IDENTITY,
			kind = { type = "ground", surface = "water", outline = STRAIGHT, shore = "natural" },
		})
		places.fill("waterfront")
		assert(#items({ quay = true, railing = true }) == 0, "a wall on a natural shore")
		local bank = {}
		for _, e in surfaced("grass") do
			table.insert(bank, e)
		end
		assert(#bank >= 1, "no grass bank")
		local low = heights(bank)
		assert(low < -1.2, `the bank only reaches {low}`)
	end,

	a_beach_on_a_terrain_lake_grades_the_terrain_to_it = function()
		map.shape({ op = "terrain_create", id = "land", center = { 0, 0, 0 }, size = { 240, 240 }, spacing = 2 })
		map.shape({ op = "terrain_sculpt", id = "land", mode = "lower", at = { 0, 40 }, radius = 40, amount = 8 })
		places.block(50)
		places.fill("waterfront", { water_level = -2, shore = "beach" })
		local sand = surfaced("sand")
		assert(#sand >= 1, "no sand")
		local graded, under = 0, 0
		for _, e in sand do
			for _, p in e.kind.outline do
				local t = terrain.height("land", p[1], p[3])
				if t then
					-- Never through the sand.
					assert(t <= p[2] + 0.02, `the terrain at ({p[1]}, {p[3]}) is {t}, over the sand at {p[2]}`)
					if p[2] < -3 then
						under += 1
						if t > p[2] - 0.6 then
							graded += 1
						end
					end
				end
			end
		end
		assert(under >= 1, "no sand under the water")
		assert(graded >= 1, `none of {under} points under the water has the terrain graded to it`)
		-- Inside the sand too, not only at its corners: the terrain follows
		-- the slope just under it.
		local inside = 0
		for _, e in sand do
			local o = e.kind.outline
			for i = 1, #o do
				local a, b = o[i], o[(i % #o) + 1]
				local c = o[((i + #o // 2 - 1) % #o) + 1]
				local mid = { (a[1] + b[1] + c[1]) / 3, (a[2] + b[2] + c[2]) / 3, (a[3] + b[3] + c[3]) / 3 }
				if geo.inside({ mid[1], mid[3] }, (function()
					local ring = {}
					for k, p in o do
						ring[k] = { p[1], p[3] }
					end
					return ring
				end)()) then
					local t = terrain.height("land", mid[1], mid[3])
					if t then
						inside += 1
						assert(t <= mid[2] + 0.3, `inside the sand the terrain stands {t - mid[2]} over its slope`)
					end
				end
			end
		end
		assert(inside >= 1, "no point inside the sand to check")
	end,

	a_jetty_reaches_into_the_water_and_its_walk_joins_the_promenade = function()
		harbour()
		local jetties = made("jetty")
		assert(#jetties >= 2, `{#jetties} jetties`)
		local ring = block()
		for _, j in jetties do
			local points = j.kind.points
			local root, tip = points[1], points[#points]
			-- Out over the water, square to the shore at z = 20.
			assert(root[2] < 20 and tip[2] > 30, `a jetty runs from z {root[2]} to {tip[2]}`)
			assert(math.abs(tip[1] - root[1]) < 0.1, "a jetty is not square to the shore")
			for _, p in points do
				assert(within(ring, p), `a jetty reaches ({p[1]}, {p[2]}) off the block`)
			end
		end
		local walks = generated.data("walks")
		local piece = walk_pieces(walks)
		local promenade, jetty = {}, 0
		for k, w in walks do
			if w.kind == "promenade" then
				promenade[piece(k)] = true
			end
		end
		for k, w in walks do
			if w.kind == "jetty" then
				jetty += 1
				assert(promenade[piece(k)], `a jetty walk at ({w.a[1]}, {w.a[3]}) is not joined to the promenade`)
				-- On the deck, not down on the water.
				assert(w.a[2] > -0.5 and w.b[2] > -0.5, `a jetty walk lies at {w.a[2]} to {w.b[2]}`)
			end
		end
		assert(jetty >= #jetties, `{jetty} jetty walk segments`)
		places.evaluates()
	end,

	a_marina_has_finger_piers = function()
		harbour({ jetties = 40, marina = true })
		local jetties = made("jetty")
		assert(#jetties >= 1, "no jetties")
		local ring = block()
		local fingers = 0
		for _, j in jetties do
			local points = j.kind.points
			local root, tip = points[1], points[#points]
			local dir = { tip[1] - root[1], tip[2] - root[2] }
			local long = math.sqrt(dir[1] ^ 2 + dir[2] ^ 2)
			dir = { dir[1] / long, dir[2] / long }
			for _, f in j.kind.fingers or {} do
				fingers += 1
				assert(f.at > 0 and f.at < long, `a finger at {f.at} of {long} m`)
				-- Its far ends stay on the block, over the water.
				local q = { root[1] + dir[1] * f.at, root[2] + dir[2] * f.at }
				for _, sign in { -1, 1 } do
					local reach = j.kind.width / 2 + f.length
					local e = { q[1] - dir[2] * sign * reach, q[2] + dir[1] * sign * reach }
					assert(within(ring, e) and e[2] > 20, `a finger reaches ({e[1]}, {e[2]})`)
				end
			end
		end
		assert(fingers >= 2, `{fingers} finger piers`)
		-- Each finger's walk joins the jetty's.
		local walks = generated.data("walks")
		local piece = walk_pieces(walks)
		local roots, count = {}, 0
		for k, w in walks do
			if w.kind == "jetty" then
				count += 1
				roots[piece(k)] = true
			end
		end
		local pieces = 0
		for _ in roots do
			pieces += 1
		end
		assert(count > #jetties * 2, `{count} jetty walk segments`)
		assert(pieces <= #jetties, `the jetty walks are in {pieces} pieces for {#jetties} jetties`)
		places.evaluates()
	end,

	jetties_round_a_pond_stay_apart_and_short_of_the_middle = function()
		places.block(50)
		places.water("pond", places.circle(22))
		places.fill("waterfront", { shore = "beach", jetties = 15, marina = true })
		local jetties = made("jetty")
		assert(#jetties >= 3, `{#jetties} jetties round the pond`)
		-- Every deck and finger as a segment.
		local segs = {}
		for _, j in jetties do
			local a, b = j.kind.points[1], j.kind.points[#j.kind.points]
			-- Short of the middle: at most 40% of the 44 m across.
			local reach = math.sqrt((b[1] - a[1]) ^ 2 + (b[2] - a[2]) ^ 2)
			assert(reach <= 0.4 * 44 + 1, `a jetty reaches {reach} m into a 44 m pond`)
			table.insert(segs, { a, b, j })
		end
		local function gap(p, a, b)
			local ab = { b[1] - a[1], b[2] - a[2] }
			local t = math.clamp(((p[1] - a[1]) * ab[1] + (p[2] - a[2]) * ab[2]) / math.max(ab[1] ^ 2 + ab[2] ^ 2, 1e-9), 0, 1)
			return math.sqrt((p[1] - a[1] - ab[1] * t) ^ 2 + (p[2] - a[2] - ab[2] * t) ^ 2)
		end
		-- No deck's tip comes near another deck.
		for i, s in segs do
			for k, o in segs do
				if i ~= k then
					local d = gap(s[2], o[1], o[2])
					assert(d > 2.4, `two jetties meet: {d} m apart`)
				end
			end
		end
	end,

	nothing_of_a_shore_lies_on_the_roads = function()
		for _, shore in { "beach", "natural", "quay" } do
			places.reset()
			harbour({ shore = shore, marina = true, jetties = 35 })
			local ring = block()
			for _, e in made("ground") do
				if e.kind.surface == "sand" or e.kind.surface == "grass" then
					for _, p in e.kind.outline do
						assert(within(ring, { p[1], p[3] }), `{shore}: a shelf reaches ({p[1]}, {p[3]})`)
					end
				end
			end
			for _, j in made("jetty") do
				for _, p in j.kind.points do
					assert(within(ring, p), `{shore}: a jetty reaches ({p[1]}, {p[2]})`)
				end
			end
		end
	end,

	-- A jetty is solid in a game: a body walks its deck from the shore end to
	-- the far one.
	a_jetty_can_be_walked_end_to_end = function()
		places.block(50)
		places.water("pond", places.circle(22))
		places.fill("waterfront", { shore = "beach", jetties = 15, marina = true })
		local j = map.list("jetty")[1]
		assert(j, "no jetty")
		local p1, p2 = j.kind.points[1], j.kind.points[#j.kind.points]
		local long = math.sqrt((p2[1] - p1[1]) ^ 2 + (p2[2] - p1[2]) ^ 2)
		-- A meter in from each end, so the body stands on the deck.
		local function on(f)
			local x, z = p1[1] + (p2[1] - p1[1]) * f, p1[2] + (p2[2] - p1[2]) * f
			return geo.transform({ x, (j.kind.deck or 0.6) + 0.05, z }, j.transform)
		end
		local r = map.route({ from = on(1 / long), to = on(1 - 1 / long), cell = 0.2 })
		assert(r.reachable, r.message)
	end,
}
