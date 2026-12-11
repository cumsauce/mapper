-- Generator for the `ground` kind: open ground between buildings, with its
-- fence, trees, parked cars and items. A `drape`d ground follows the terrain
-- (lib/lot/drape); water is drawn by lib/lot/water, sand by lib/lot/sand,
-- items by lib/lot/models. A walk's `deck` lifts its points off the ground
-- (over water, out along a jetty) to that height.
local vec = require("vec")
local place = require("lot/place")
local drape = require("lot/drape")
local water = require("lot/water")
local sand = require("lot/sand")
local models = require("lot/models")
local trodden = require("lot/trodden")
local aisles = require("lot/aisles")

-- Parking bays: width, depth, and the repeat of two rows and an aisle.
local BAY, DEEP, ROWS = aisles.BAY, aisles.DEEP, aisles.ROWS

local COLORS = {
	paving = "#9a968e",
	asphalt = "#45464a",
	parking = "#45464a",
	grass = "#58713d",
	dirt = "#7c6248",
	gravel = "#8d8a83",
	water = "#2d566bd0",
	sand = "#cdb88f",
	plaza = "#a39d92",
}

-- Meters between the lines a draped ground is cut at.
local CELL = 3

-- u32 wrapping multiply.
local function mul(a, b)
	local al, ah = a % 65536, a // 65536
	local bl, bh = b % 65536, b // 65536
	return (((ah * bl + al * bh) % 65536) * 65536 + al * bl) % 4294967296
end

local function inside(ring, p)
	return geo.inside(p, ring)
end

local function build(ctx, e)
	if e.hidden then
		return
	end
	local k = e.kind
	local surface = k.surface or "paving"
	local fence, trees, cars = k.fence or 0, k.trees or 0, k.cars or 0
	local props = k.props or {}
	local n = #k.outline
	local world, ring = {}, {}
	for i, p in ipairs(k.outline) do
		world[i] = geo.transform(p, e.transform)
		ring[i] = { world[i][1], world[i][3] }
	end
	-- Holes, such as a pond the ground goes round: nothing is laid in them.
	local holes, hole_world = {}, {}
	for _, hole in k.holes or {} do
		if #hole >= 3 then
			local plan_ring = {}
			for i, p in hole do
				local w = geo.transform(p, e.transform)
				hole_world[#hole_world + 1] = w
				plan_ring[i] = { w[1], w[3] }
			end
			holes[#holes + 1] = plan_ring
		end
	end
	-- On the ground: inside the outline and in no hole.
	local function on(p)
		if not inside(ring, p) then
			return false
		end
		for _, hole in holes do
			if inside(hole, p) then
				return false
			end
		end
		return true
	end
	-- The longest side sets the grain: stripes and rows run square to it.
	local long = geo.longest(ring)
	local along = vec.unit(vec.sub(ring[long % n + 1], ring[long]))
	-- Into the shape, whichever way it is wound.
	local sign = geo.area(ring) < 0 and -1 or 1
	local into = vec.scale(vec.right(along), sign)
	local origin = ring[long]
	local function localp(p)
		local r = vec.sub(p, origin)
		return { vec.dot(r, along), vec.dot(r, into) }
	end
	local parking = surface == "parking"
	-- A local [x, z] on the map's plan.
	local function plan(q)
		local w = geo.transform({ q[1], 0, q[2] }, e.transform)
		return { w[1], w[3] }
	end
	local material
	if surface == "water" then
		material = nil
	elseif surface == "sand" then
		material = sand.material(geo.seed(e.id) % 9973)
	else
		local recipe = {
			age = if k.weather ~= nil then k.weather else 0.3,
			grain = 0.5,
			seed = geo.seed(e.id) % 4,
		}
		-- Feet wear trodden lines along the ground's walks.
		recipe.paths = trodden.wear(k.walks, plan, localp, recipe.age)
		if parking then
			recipe.marks = { {
				kind = 0,
				rect = { -2000, 2000, 0.5, 2000 },
				color = { 0.85, 0.85, 0.82, 1 },
				height = 0,
				roughness = -1,
				metallic = 0,
				slot = -1,
				slant = 0,
				wears = true,
			} }
			recipe.marks[1]["repeat"] = { ROWS, DEEP * 2, BAY, 0.12 }
		elseif surface == "plaza" then
			-- Square setts: joints sunk a little, both ways.
			recipe.marks = {}
			for _, every in { { 0.5, 0.025, 0, 0 }, { 0, 0, 0.5, 0.025 } } do
				local joint = {
					kind = 0,
					rect = { -2000, 2000, -2000, 2000 },
					color = { 0.42, 0.4, 0.37, 0.7 },
					height = -0.004,
					roughness = 0.95,
					metallic = 0,
					slot = -1,
					slant = 0,
					wears = false,
				}
				joint["repeat"] = every
				recipe.marks[#recipe.marks + 1] = joint
			end
		end
		material = paint.material({ materials = { COLORS[surface] }, recipe = recipe })
	end
	local d = draw.new()
	local heights = {}
	for i, p in ipairs(world) do
		heights[i] = p[2]
	end
	-- Draped only over a terrain; off one it is the flat surface as before.
	local draped = k.drape == true and surface ~= "water"
	if draped then
		local any = false
		for _, p in ipairs(ring) do
			if terrain.ground(p[1], p[2]) ~= nil then
				any = true
				break
			end
		end
		draped = any
	end
	local lift, ease = k.lift or 0.1, k.ease or 3
	if surface == "water" then
		water.draw(d, ring, world, localp, geo.seed(e.id) % 9973)
	elseif draped then
		local known = {}
		local function at(p)
			local key = string.format("%.3f %.3f", p[1], p[2])
			local h = known[key]
			if h == nil then
				h = drape.height(ring, heights, lift, ease, p)
				known[key] = h
			end
			return { p[1], h, p[2] }
		end
		for _, t in ipairs(drape.pieces(ring, CELL, holes)) do
			local a, b, c = at(t[1]), at(t[2]), at(t[3])
			local uv = { localp(t[1]), localp(t[2]), localp(t[3]) }
			d:textured(material, { a, b, c, c }, { uv[1], uv[2], uv[3], uv[3] }, { 0, 1, 0 })
		end
	end
	-- The flat surface's triangles in plan with their corner heights, to
	-- stand items on what is drawn.
	local spans = {}
	if surface ~= "water" and not draped then
		local corners, flat = world, ring
		local triangles
		if #holes > 0 then
			corners, flat = table.clone(world), table.clone(ring)
			for _, w in hole_world do
				corners[#corners + 1] = w
				flat[#flat + 1] = { w[1], w[3] }
			end
			triangles = geo.fill(ring, holes)
		else
			triangles = geo.triangulate(ring)
		end
		for _, t in ipairs(triangles) do
			local p = { corners[t[1]], corners[t[2]], corners[t[3]] }
			local uv = { localp(flat[t[1]]), localp(flat[t[2]]), localp(flat[t[3]]) }
			-- A repeated corner pads the triangle out to a quad.
			d:textured(material, { p[1], p[2], p[3], p[3] }, { uv[1], uv[2], uv[3], uv[3] }, { 0, 1, 0 })
			spans[#spans + 1] = p
		end
	end
	-- The height of the drawn flat surface over a plan point, or nil off it.
	local function span_height(q)
		for _, t in spans do
			local a, b, c = t[1], t[2], t[3]
			local d0 = (b[3] - c[3]) * (a[1] - c[1]) + (c[1] - b[1]) * (a[3] - c[3])
			if math.abs(d0) > 1e-9 then
				local u = ((b[3] - c[3]) * (q[1] - c[1]) + (c[1] - b[1]) * (q[2] - c[3])) / d0
				local w = ((c[3] - a[3]) * (q[1] - c[1]) + (a[1] - c[1]) * (q[2] - c[3])) / d0
				local x = 1 - u - w
				if u >= -1e-4 and w >= -1e-4 and x >= -1e-4 then
					return u * a[2] + w * b[2] + x * c[2]
				end
			end
		end
		return nil
	end
	local function edge_height(p)
		-- Of the nearest corner pair, along the edge.
		local bestgap, h
		for i = 1, n do
			local j = i % n + 1
			local dd = vec.sub(ring[j], ring[i])
			local t = math.clamp(vec.dot(vec.sub(p, ring[i]), dd) / math.max(vec.dot(dd, dd), 1e-6), 0, 1)
			local gap = vec.length(vec.sub(p, vec.add(ring[i], vec.scale(dd, t))))
			if not bestgap or gap < bestgap then
				bestgap = gap
				h = world[i][2] + (world[j][2] - world[i][2]) * t
			end
		end
		return h or 0
	end
	local function height(p)
		if draped then
			return drape.height(ring, heights, lift, ease, p, nil)
		end
		return span_height(p) or edge_height(p)
	end
	local seed = geo.seed(e.id)
	local function chance(m)
		local h = mul(bit32.bxor(seed, mul(m, 0x9e3779b1)), 0x2c1b3c6d)
		return (h // 256) / 16777216
	end
	if fence > 0 then
		for i = 1, n do
			local a, b = ring[i], ring[i % n + 1]
			local ab = vec.sub(b, a)
			local side = vec.length(ab)
			local facing = vec.right(vec.unit(ab))
			local posts = math.max(1, math.ceil(geo.length(a, b) / 2))
			for m = 0, posts - 1 do
				local p = vec.add(a, vec.scale(ab, m / posts))
				place.block(d, "#6a5844", vec.at(p, height(p)), facing, { 0.1, fence, 0.1 })
				local mid = vec.add(a, vec.scale(ab, (m + 0.5) / posts))
				for _, up in { fence * 0.45, fence * 0.85 } do
					local base = vec.at(mid, height(mid) + up)
					place.block(d, "#7d6950", base, facing, { side / posts, 0.08, 0.04 })
				end
			end
		end
	end
	local function world_of(q)
		return vec.add(origin, vec.add(vec.scale(along, q[1]), vec.scale(into, q[2])))
	end
	if trees > 0 then
		local lo, hi = { math.huge, math.huge }, { -math.huge, -math.huge }
		for _, p in ipairs(ring) do
			local q = localp(p)
			lo = { math.min(lo[1], q[1]), math.min(lo[2], q[2]) }
			hi = { math.max(hi[1], q[1]), math.max(hi[2], q[2]) }
		end
		local columns = math.min(math.max(math.floor((hi[1] - lo[1]) / trees), 0), 200)
		local rows = math.min(math.max(math.floor((hi[2] - lo[2]) / trees), 0), 200)
		local m = 0
		for j = 0, rows - 1 do
			for i = 0, columns - 1 do
				if m >= 600 then
					break
				end
				local q = { lo[1] + (i + 0.5) * trees, lo[2] + (j + 0.5) * trees }
				local wander = { chance(m * 3) - 0.5, chance(m * 3 + 1) - 0.5 }
				local p = world_of(vec.add(q, vec.scale(wander, trees * 0.6)))
				if on(p) then
					local id = e.id .. "#tree" .. m
					place.stand(ctx, d, e, props, "tree", id, vec.at(p, height(p)), along)
				end
				m = m + 1
			end
		end
	end
	-- The bays a game can park in, with the aisle point a car drives from.
	local bays = {}
	if parking then
		-- Bays start where the painted stripes do.
		local count = 0
		local depth, low, high = 0, 0, 0
		for _, p in ipairs(ring) do
			local q = localp(p)
			depth = math.max(depth, q[2])
			low = math.min(low, q[1])
			high = math.max(high, q[1])
		end
		local row = 0.5
		while row < depth and count < 2000 do
			for _, half in { 0, DEEP } do
				local x = math.floor(low / BAY) * BAY + BAY / 2
				while x < high and count < 2000 do
					local q = { x, row + half + DEEP / 2 }
					local fits = true
					for _, c in { { -1, -1 }, { 1, -1 }, { 1, 1 }, { -1, 1 } } do
						if not on(world_of(vec.add(q, { c[1] * BAY / 2, c[2] * DEEP / 2 }))) then
							fits = false
							break
						end
					end
					count = count + 1
					local facing = half == 0 and into or vec.scale(into, -1)
					if fits and #bays < 2000 then
						local p = world_of(q)
						-- The aisle behind the bay; the first row backs onto the
						-- lot's edge, so it is reached from there.
						local back = if half == 0 then -1 else 1
						local aisle = world_of({ x, q[2] + back * (DEEP / 2 + 3) })
						if not inside(ring, aisle) then
							aisle = world_of({ x, q[2] + back * (DEEP / 2 - 0.05) })
						end
						bays[#bays + 1] = {
							at = vec.at(p, height(p)),
							heading = math.deg(math.atan2(facing[1], facing[2])),
							size = { BAY, DEEP },
							kind = "lot",
							owner = e.id,
							access = vec.at(aisle, height(aisle)),
						}
					end
					if fits and chance(7000 + count) < cars then
						local p = world_of(q)
						local id = e.id .. "#car" .. count
						place.stand(ctx, d, e, props, "parked_car", id, vec.at(p, height(p)), facing)
					end
					x = x + BAY
				end
			end
			row = row + ROWS
		end
	end
	local joints = models.joints(k.items or {}, plan)
	for m, item in ipairs(k.items or {}) do
		local at = plan(item.at)
		local facing = along
		if item.facing then
			local turn = math.rad(item.facing)
			local ahead = plan({ item.at[1] + math.sin(turn), item.at[2] + math.cos(turn) })
			facing = vec.unit(vec.sub(ahead, at))
		end
		local to = item.to and plan(item.to)
		local id = e.id .. "#" .. item.kind .. m
		models.draw(ctx, d, e, props, item, id, vec.at(at, height(at)), facing, to, height, joints[m])
	end
	d:emit(e.id, e.name, e.group)
	if #bays > 0 then
		ctx.out.data("parking", bays)
	end
	-- A walk's points off the ground (a jetty's, over the water) lie at its
	-- `deck` height when it has one.
	local function walk_height(p, w, q)
		if w and w.deck ~= nil and q and not on(p) then
			return geo.transform({ q[1], w.deck, q[2] }, e.transform)[2]
		end
		return height(p)
	end
	local walks = trodden.segments(k.walks, plan, walk_height, e.id) or {}
	-- A car park's aisles, unless the ground gives its own.
	if parking then
		local own = false
		for _, w in k.walks or {} do
			if w.kind == "aisle" then
				own = true
			end
		end
		if not own then
			local function same(p)
				return p
			end
			for _, s in trodden.segments(aisles.walks(ring), same, height, e.id) or {} do
				walks[#walks + 1] = s
			end
		end
	end
	if #walks > 0 then
		ctx.out.data("walks", walks)
	end
end

return function(ctx)
	for _, e in ipairs(ctx.entities("ground")) do
		build(ctx, e)
	end
end
