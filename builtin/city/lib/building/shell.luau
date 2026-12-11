-- A building from its footprint, split into floors and window bays
--.
local v = require("vec")
local C = require("interior/consts")
local plan_lib = require("interior/plan")
local interior_build = require("interior/build")
local outline = require("building/outline")
local roof_lib = require("building/roof")
local facade_lib = require("building/facade")
local garage = require("building/garage")
local data = require("building/data")
local service_lib = require("building/service")
local plinth = require("building/plinth")

local TRIM = 0.25
local OUT = 0.12
-- How high a door's threshold stands.
local THRESHOLD = 0.03
-- How thick a parapet is.
local PARAPET = 0.2
-- How near another building's outline a wall is to stand against it: two
-- cornices' overhangs and a little, so trims in a narrow gap never meet.
local TOUCH = 0.3
-- Meters between the points a wall is checked against neighbours at.
local STEP = 0.25
-- A window with a light on.
local LIT = "glow:#ffd48a"
-- Glass that is looked through from inside.
local CLEAR = "#9fc3d860"

local M = {}

-- Every visible building's footprint in the world with its bounds, for
-- finding where buildings touch.
function M.footprints(buildings)
	local out = {}
	for _, e in ipairs(buildings) do
		if e.hidden or type(e.kind.footprint) ~= "table" then
			continue
		end
		local ring = {}
		local lo, hi = { math.huge, math.huge }, { -math.huge, -math.huge }
		for i, p in ipairs(e.kind.footprint) do
			local q = geo.transform({ p[1], 0, p[2] }, e.transform)
			ring[i] = { q[1], q[3] }
			lo = { math.min(lo[1], q[1]), math.min(lo[2], q[3]) }
			hi = { math.max(hi[1], q[1]), math.max(hi[2], q[3]) }
		end
		out[#out + 1] = { id = e.id, ring = ring, lo = lo, hi = hi }
	end
	return out
end

-- The footprints of the buildings round `e` (its own among them).
function M.neighbours(ctx, e)
	local mine = M.footprints({ e })[1]
	if not mine then
		return {}
	end
	local pad = 1
	return M.footprints(
		ctx.near("building", { mine.lo[1] - pad, mine.lo[2] - pad, mine.hi[1] + pad, mine.hi[2] + pad })
	)
end

-- `ring` less where it overlaps the footprint of a neighbour in `others`
-- with an earlier ID, so of two lots that overlap a little (a lot splitter's
-- rounding) exactly one gives way and no floor, roof or wall is drawn twice.
-- A ring that would lose more than a tenth, or split, is kept as it is.
function M.yield(ring, id, others)
	local lo, hi = { math.huge, math.huge }, { -math.huge, -math.huge }
	for _, p in ring do
		lo = { math.min(lo[1], p[1]), math.min(lo[2], p[2]) }
		hi = { math.max(hi[1], p[1]), math.max(hi[2], p[2]) }
	end
	local cut = {}
	for _, o in others or {} do
		if o.id < id and o.lo[1] < hi[1] and o.hi[1] > lo[1] and o.lo[2] < hi[2] and o.hi[2] > lo[2] then
			cut[#cut + 1] = o.ring
		end
	end
	if #cut == 0 then
		return ring
	end
	local left = geo.boolean({ ring }, cut, "difference")
	local whole = geo.area(ring)
	if #left ~= 1 then
		return ring
	end
	local kept = left[1]
	if geo.area(kept) < 0 then
		local flipped = {}
		for i = #kept, 1, -1 do
			flipped[#flipped + 1] = kept[i]
		end
		kept = flipped
	end
	local area = geo.area(kept)
	if area < whole * 0.9 or whole - area < 1e-4 then
		return ring
	end
	return kept
end

-- Whether `p` lies on the outline of a footprint in `others` but `id`'s:
-- a corner where a neighbour's wall carries on.
local function touches(others, id, p)
	for _, o in ipairs(others or {}) do
		if o.id == id
			or p[1] < o.lo[1] - TOUCH
			or p[1] > o.hi[1] + TOUCH
			or p[2] < o.lo[2] - TOUCH
			or p[2] > o.hi[2] + TOUCH
		then
			continue
		end
		local r = o.ring
		for i = 1, #r do
			local a, b = r[i], r[i % #r + 1]
			local ab = v.sub(b, a)
			local t = math.clamp(v.dot(v.sub(p, a), ab) / math.max(v.dot(ab, ab), 1e-12), 0, 1)
			if v.length(v.sub(p, v.add(a, v.scale(ab, t)))) < TOUCH then
				return true
			end
		end
	end
	return false
end

-- Whether plan point `p` lies inside a footprint in `others` but `id`'s.
local function within(others, id, p)
	for _, o in ipairs(others or {}) do
		if o.id ~= id and p[1] >= o.lo[1] and p[1] <= o.hi[1] and p[2] >= o.lo[2] and p[2] <= o.hi[2] and geo.inside(p, o.ring) then
			return true
		end
	end
	return false
end

-- A request for a copy of a group, facing `outward`.
local art = require("art")

local function copy(e, prefab, id, place, outward)
	return {
		id = id,
		prefab = prefab,
		transform = {
			translation = place,
			rotation = { 0, math.atan2(outward[1], outward[2]), 0 },
			scale = { 1, 1, 1 },
		},
		hidden = e.hidden or false,
		group = e.group,
	}
end

-- The kind's `grade` (the ground's height over the floor at each footprint
-- corner) as the ground's world height at a plan point, weighted by
-- inverse squared distance to the corners; nil without one.
function M.ground_line(e, base)
	local grade, footprint = e.kind.grade, e.kind.footprint
	if type(grade) ~= "table" or #grade ~= #footprint then
		return nil
	end
	local corners = {}
	for i, p in ipairs(footprint) do
		local q = geo.transform({ p[1], 0, p[2] }, e.transform)
		corners[i] = { q[1], q[3], base + (tonumber(grade[i]) or 0) }
	end
	return function(p)
		local sum, weight = 0, 0
		for _, c in ipairs(corners) do
			local d2 = (c[1] - p[1]) ^ 2 + (c[2] - p[2]) ^ 2
			if d2 < 1e-6 then
				return c[3]
			end
			sum += c[3] / d2
			weight += 1 / d2
		end
		return sum / weight
	end
end

-- `col` collects the game data (building/data).
function M.build(ctx, e, col, others)
	local kind = e.kind
	local facade = facade_lib.resolve(kind.facade)
	local inside = kind.interior
	local place_world = function(p)
		return geo.transform(p, e.transform)
	end
	-- Footprint corners in the world, wound so that area is positive.
	local ring = {}
	for i, p in ipairs(kind.footprint) do
		local q = place_world({ p[1], 0, p[2] })
		ring[i] = { q[1], q[3] }
	end
	if geo.area(ring) < 0 then
		local flipped = {}
		for i = #ring, 1, -1 do
			flipped[#flipped + 1] = ring[i]
		end
		ring = flipped
	end
	ring = M.yield(ring, e.id, others)
	if type(kind.garage) == "table" then
		garage.build(ctx, e, facade, kind.garage, ring, col)
		return
	end
	local base = e.transform.translation[2]
	-- Where a slope rises against a wall (`grade`), openings under the
	-- ground are left out: the wall is blind there.
	local ground_at = M.ground_line(e, base)
	local function under(p, y)
		return ground_at ~= nil and ground_at(p) > y - 0.05
	end
	local function level(floor)
		if floor == 0 then
			return base
		end
		return base + facade.ground_height + (floor - 1) * facade.floor_height
	end
	local tiers = outline.tiers(ctx, e, facade, ring)
	local d = draw.new()
	-- The longest wall gets the door.
	-- Walls a neighbour stands against (0-based edges) are blind: no
	-- windows or doors. A front against one moves to the longest free wall.
	local shared = {}
	for i = 0, #ring - 1 do
		shared[i] = touches(others, e.id, v.scale(v.add(ring[i + 1], ring[(i + 1) % #ring + 1]), 0.5))
	end
	local front = outline.front(ring)
	if shared[front] then
		local longest = -1
		for i = 0, #ring - 1 do
			local l = geo.length(ring[i + 1], ring[(i + 1) % #ring + 1])
			if not shared[i] and l > longest then
				front, longest = i, l
			end
		end
	end
	local frame = nil
	if inside then
		frame = plan_lib.frame(ring, front, tiers, facade.floors)
		if not frame then
			ctx.out.warn(e.id .. ": a floor is too small inside its walls for an interior, so it is solid")
		end
	end
	local hollow = frame ~= nil
	local function put(slot, id, place, outward)
		local s = facade.slots[slot]
		if not s then
			return false
		end
		ctx.out.place(copy(e, s.prefab, id, place, outward))
		return true
	end
	-- Whether a slot wants this bay of this floor.
	local function wants(slot, floor, n)
		local s = facade.slots[slot]
		if not s then
			return false
		end
		if n % math.max(s.every or 0, 1) ~= 0 then
			return false
		end
		return s.floors == nil or (floor >= s.floors[1] and floor <= s.floors[2])
	end
	local windows = {}
	-- Pieces of art drawn so far this build, and whether a shop sign hangs yet.
	local built, signed = {}, false
	-- A service door at the back or a side: by default where there is an
	-- interior (in a bay whose inside the front door's walk reaches),
	-- `service_door: true` asks for one anyway and false for none.
	local service = nil
	local want = kind.service_door
	if want == true or (want == nil and frame ~= nil) then
		local found = {}
		for _, c in ipairs(service_lib.candidates(ring, front, facade, shared)) do
			if not under(c.wall, base + 0.3) then
				found[#found + 1] = c
			end
		end
		if frame and #found > 0 then
			local door_u = plan_lib.entrance(ring, front, facade) + frame.shift
			local points = {}
			for i, c in ipairs(found) do
				points[i] = frame.plan(c.inside)
			end
			local ok = interior_build.reachable(frame, facade, inside, door_u, points)
			for i, c in ipairs(found) do
				if ok[i] then
					service = c
					service.plan = { inside = points[i], wall = frame.plan(c.wall) }
					break
				end
			end
		else
			service = found[1]
		end
	end
	-- The doors, as the facade cuts them: for the game data.
	local entrance, back_entrance = nil, nil
	for t = 0, #tiers - 1 do
		local tier = tiers[t + 1]
		local from, to, tring = tier.from, tier.to, tier.ring
		local top = level(to)
		local top_tier = t + 1 == #tiers
		-- The parapet's inner line, mitred at the corners.
		local inner = outline.inset(tring, PARAPET)
		if inner and #inner ~= #tring then
			inner = nil
		end
		-- Corners where a neighbour's wall carries on: trims stop square there.
		local touching = {}
		for i, p in ipairs(tring) do
			touching[i] = touches(others, e.id, p)
		end
		for edge = 0, #tring - 1 do
			local a, b = tring[edge + 1], tring[(edge + 1) % #tring + 1]
			local width = geo.length(a, b)
			if width < 0.05 then
				continue
			end
			local along = v.unit(v.sub(b, a))
			-- With positive area the inside is to the right of each edge.
			local outward = v.scale(v.right(along), -1)
			-- a + along * s + outward * -depth, without the temporaries.
			local a1, a2, l1, l2, o1, o2 = a[1], a[2], along[1], along[2], outward[1], outward[2]
			local function point(s, depth)
				local back = -depth
				return { a1 + l1 * s + o1 * back, a2 + l2 * s + o2 * back }
			end
			local toward = { outward[1], 0, outward[2] }
			-- Where along the wall a neighbour stands against it: blind there,
			-- with no cornice or pilaster. `free` are the spans that are not.
			local function against(at)
				return touches(others, e.id, point(at, 0))
			end
			local free = {}
			do
				local count = math.max(1, math.ceil(width / STEP))
				local start = nil
				for k = 0, count do
					local at = width * k / count
					if not against(at) then
						start = start or at
					elseif start then
						-- Ends at the last free point: more than TOUCH from the
						-- neighbour, so a square end there stays clear of it.
						local stop = width * (k - 1) / count
						if stop - start > 0.2 then
							free[#free + 1] = { start, stop }
						end
						start = nil
					end
				end
				if start and width - start > 0.2 then
					free[#free + 1] = { start, width }
				end
			end
			local party = #free == 0
			local bays = math.max(1, math.floor(width / facade.bay))
			local bay = width / bays
			for floor = from, to - 1 do
				local low = level(floor)
				local height = level(floor + 1) - low
				local function find(field)
					for i = #facade.bands, 1, -1 do
						local band = facade.bands[i]
						if floor >= (band.from or 0) and (band.to == nil or floor <= band.to) and band[field] ~= nil then
							return band[field]
						end
					end
					return nil
				end
				local wall = find("wall") or (floor == 0 and facade.ground or facade.wall)
				local wide = find("window_width") or facade.window_width
				local tall = find("window_height") or facade.window_height
				local up = find("sill") or facade.sill
				for n = 0, bays - 1 do
					local left = n * bay
					local middle = left + bay / 2
					local party = against(middle)
					local tag = string.format("%d-%d-%d-%d", t, edge, floor, n)
					local main = floor == 0 and edge == front and n == math.floor(bays / 2)
					local back_door = floor == 0
						and t == 0
						and service ~= nil
						and edge == service.edge
						and n == service.n
					local door = main or back_door
					local w, sill, h
					if door then
						-- A threshold a little over the ground, so the doorway's
						-- floor never lies on the ground the building stands on.
						w, sill, h = math.min(hollow and 1.4 or 1.2, bay - 0.3), THRESHOLD, 2.4
					elseif floor == 0 and facade.shopfront then
						w, sill, h = bay - 0.5, 0.4, height - 1.2
					else
						w, sill, h = wide, up, tall
					end
					w = math.min(w, bay - 0.2)
					h = math.min(h, height - sill - 0.2)
					-- Blind where the ground stands over the opening's foot.
					if not main and under(point(middle, 0), low + sill) then
						party = true
						door = false
					end
					if door then
						local found = {
							at = v.at(point(middle, 0), low),
							inside = v.at(point(middle, C.SHELL + C.BODY + 0.15), low),
							outside = v.at(point(middle, -1.5), low),
							outward = outward,
							width = w,
						}
						if main then
							entrance = found
						else
							back_entrance = found
						end
					end
					if floor == 0 and not door and not party and wants("ground_bay", floor, n) then
						put("ground_bay", e.id .. "#g" .. tag, v.at(point(middle, 0), low), outward)
					end
					local o = nil
					if w > 0.2 and h > 0.2 and not (party and not door) then
						o = { from = middle - w / 2, to = middle + w / 2, bottom = low + sill, top = low + sill + h }
					end
					local function panel(pfrom, pto, bottom, ptop)
						if pto - pfrom > 1e-3 and ptop - bottom > 1e-3 then
							d:wall(wall, point(pfrom, 0), point(pto, 0), bottom, ptop, outward)
							-- The same wall seen from the room behind it.
							pfrom, pto = math.max(pfrom, C.SHELL), math.min(pto, width - C.SHELL)
							if hollow and pto - pfrom > 1e-3 then
								d:wall(
									C.PLASTER,
									point(pfrom, C.SHELL),
									point(pto, C.SHELL),
									bottom,
									ptop,
									v.scale(outward, -1)
								)
							end
						end
					end
					if not o then
						panel(left, left + bay, low, low + height)
						continue
					end
					panel(left, o.from, low, low + height)
					panel(o.to, left + bay, low, low + height)
					panel(o.from, o.to, low, o.bottom)
					panel(o.from, o.to, o.top, low + height)
					local depth = hollow and C.SHELL or facade.recess
					if depth > 0 then
						for _, s in ipairs({ { o.from, 1 }, { o.to, -1 } }) do
							d:wall(facade.trim, point(s[1], 0), point(s[1], depth), o.bottom, o.top, v.scale(along, s[2]))
						end
						for _, s in ipairs({ { o.bottom, 1 }, { o.top, -1 } }) do
							local y = s[1]
							d:quad(facade.trim, {
								v.at(point(o.from, 0), y),
								v.at(point(o.to, 0), y),
								v.at(point(o.to, depth), y),
								v.at(point(o.from, depth), y),
							}, { 0, s[2], 0 })
						end
					end
					-- Which windows are lit stays the same between builds.
					local spot = geo.seed(e.id .. "/" .. tag)
					local on = not door and (spot % 1000) / 1000 < facade.lit
					if floor == 0 and not door and facade.awning then
						local function outp(s, dd, y)
							return v.at(point(s, -dd), y)
						end
						local atop, alow = o.top + 0.35, o.top - 0.15
						local p = {
							outp(o.from, 0.02, atop),
							outp(o.to, 0.02, atop),
							outp(o.to, 0.9, alow),
							outp(o.from, 0.9, alow),
						}
						d:quad(facade.awning, p, { 0, 1, 0 })
						d:quad(facade.awning, p, { 0, -1, 0 })
					end
					if floor > 0 and not party and wants("balcony", floor, n) then
						put("balcony", e.id .. "#b" .. tag, v.at(point(middle, 0), o.bottom), outward)
					elseif not party then
						-- The built-in fittings, seeded so they stay put between builds.
						local fit = facade.fittings
						local column = geo.seed(e.id .. "/column/" .. t .. "/" .. edge .. "/" .. n) % 1000 / 1000
						-- Only where the air outside the wall is clear of other buildings.
						-- Kept off the wall's ends, where another wall may turn
						-- out across them.
						local clear = not within(others, e.id, point(middle, -1.5))
						local inside_ends = middle - 1.4 >= 1.3 and middle + 1.4 <= width - 1.3
						if clear and inside_ends and floor > 0 and not door and fit.balcony and column < fit.balcony and bay >= 2.9 and not facade.slots.balcony then
							-- Its slab's top a hand over the floor's line, off any band.
							art.place(ctx, built, "balcony", e.id .. "#fb" .. tag, v.at(point(middle, 0), low - 0.165), outward, e.group)
						elseif clear and middle >= 0.95 and middle <= width - 0.95 and floor > 0 and not door and fit.window_ac and (spot % 997) / 997 < fit.window_ac then
							art.place(ctx, built, "window_ac", e.id .. "#fa" .. tag, v.at(point(middle, 0), o.bottom), outward, e.group)
						end
						if floor == 0 and main and fit.lamp then
							art.place(ctx, built, "wall_lamp", e.id .. "#fl", v.at(point(o.to + 0.4, 0), o.top - 0.2), outward, e.group)
						elseif floor == 0 and not door and fit.sign and facade.shopfront and not signed and o.to + 0.9 < left + bay then
							signed = true
							art.place(ctx, built, "shop_sign", e.id .. "#fs", v.at(point(o.to + 0.45, 0), o.top + 0.1), outward, e.group)
						end
					end
					-- A hollow building's panes sit mid-wall, and its doorway is open.
					depth = hollow and depth / 2 or depth
					local sill_at = v.at(point(middle, depth), o.bottom)
					if main and put("door", e.id .. "#door", sill_at, outward) then
						continue
					end
					if facade.window_prefab and floor > 0 then
						windows[#windows + 1] = copy(e, facade.window_prefab, e.id .. "#w" .. tag, sill_at, outward)
					elseif not (hollow and door) then
						local mat
						if door then
							mat = facade.door
						elseif on then
							mat = LIT
						elseif hollow then
							mat = CLEAR
						else
							mat = facade.glass
						end
						d:quad(mat, {
							v.at(point(o.from, depth), o.bottom),
							v.at(point(o.to, depth), o.bottom),
							v.at(point(o.to, depth), o.top),
							v.at(point(o.from, depth), o.top),
						}, toward)
					end
				end
			end
			if facade.pilasters > 0 and not party and #free == 1 and free[1][1] == 0 and free[1][2] == width then
				local half = math.min(facade.pilasters / 2, width / 2)
				-- The ground floor keeps its own front.
				local foot, head = level(math.max(from, 1)), top - TRIM
				for n = 0, bays do
					if foot >= head then
						break
					end
					local s = math.clamp(n * bay, half, width - half)
					d:wall(facade.trim, point(s - half, -OUT), point(s + half, -OUT), foot, head, outward)
					for _, end_ in ipairs({ { s - half, -1 }, { s + half, 1 } }) do
						d:wall(
							facade.trim,
							point(end_[1], 0),
							point(end_[1], -OUT),
							foot,
							head,
							v.scale(along, end_[2])
						)
					end
				end
			end
			-- A cornice over the ground floor and one under each parapet;
			-- none along a wall a neighbour stands against, where it would
			-- run into the neighbour or lie on its roof.
			local ys = {}
			if from == 0 and to > 1 then
				ys[#ys + 1] = level(1)
			end
			ys[#ys + 1] = top
			for c = 0, #ys - 1 do
				local y = ys[c + 1]
				local low, high = y - TRIM, y
				for _, span in free do
					-- Past a free corner the trim runs on to meet the next
					-- wall's (mitred); where a neighbour is near it stops
					-- square, so neighbours' trims never overlap.
					local s0, s1 = span[1], span[2]
					local free_a = s0 == 0 and not touching[edge + 1]
					local free_b = s1 == width and not touching[(edge + 1) % #tring + 1]
					local in_a, in_b = point(s0, 0), point(s1, 0)
					local outer_a = point(if free_a then -OUT else s0, -OUT)
					local outer_b = point(if free_b then width + OUT else s1, -OUT)
					d:wall(facade.trim, outer_a, outer_b, low, high, outward)
					if not free_a then
						d:wall(facade.trim, outer_a, in_a, low, high, v.scale(along, -1))
					end
					if not free_b then
						d:wall(facade.trim, in_b, outer_b, low, high, along)
					end
					for _, side in ipairs({ { high, 1 }, { low, -1 } }) do
						local hgt = side[1]
						d:quad(facade.trim, {
							v.at(in_a, hgt),
							v.at(in_b, hgt),
							v.at(outer_b, hgt),
							v.at(outer_a, hgt),
						}, { 0, side[2], 0 })
					end
				end
				for n = 0, bays - 1 do
					local middle = (n + 0.5) * bay
					if not against(middle) then
						local id = string.format("%s#c%d-%d-%d-%d", e.id, t, edge, c, n)
						put("cornice", id, v.at(point(middle, -OUT), low), outward)
					end
				end
			end
			local pitched_top = top_tier and facade.roof_shape ~= "flat"
			if facade.parapet > 0 and not pitched_top then
				-- A wall PARAPET thick with a coping, so its inside never lies
				-- on a taller neighbour's wall.
				local hgt = top + facade.parapet
				local ia = if inner then inner[edge + 1] else point(0, PARAPET)
				local ib = if inner then inner[(edge + 1) % #tring + 1] else point(width, PARAPET)
				d:wall(facade.wall, a, b, top, hgt, outward)
				d:wall(facade.wall, ia, ib, top, hgt, v.scale(outward, -1))
				d:quad(facade.trim, { v.at(a, hgt), v.at(b, hgt), v.at(ib, hgt), v.at(ia, hgt) }, { 0, 1, 0 })
			end
		end
		if not top_tier then
			d:floor(facade.roof, tring, top)
		end
	end
	local crown = tiers[#tiers].ring
	local roof = level(facade.floors)
	local cap = nil
	if facade.roof_shape == "mansard" then
		cap = outline.inset(crown, math.max(facade.roof_height * 0.6, 0.3))
	end
	if cap then
		for i = 1, #crown do
			local j = i % #crown + 1
			local out = v.scale(v.right(v.unit(v.sub(crown[j], crown[i]))), -1)
			local high = roof + facade.roof_height
			d:quad(
				facade.roof,
				{ v.at(crown[i], roof), v.at(crown[j], roof), v.at(cap[j], high), v.at(cap[i], high) },
				{ out[1], 0.5, out[2] }
			)
		end
		d:floor(facade.roof, cap, roof + facade.roof_height)
	elseif (facade.roof_shape == "gable" or facade.roof_shape == "hip") and #crown == 4 then
		roof_lib.pitched(d, crown, roof, facade)
	elseif (facade.roof_shape == "gable" or facade.roof_shape == "hip") and roof_lib.skeletal(d, crown, roof, facade) then
		-- Drawn over any footprint from its skeleton.
	else
		if facade.roof_shape ~= "flat" then
			ctx.out.warn(e.id .. ": this footprint cannot take that roof, so it is flat; try mansard")
		end
		d:floor(facade.roof, crown, roof)
		if facade.clutter and not facade.slots.roof then
			roof_lib.plant(ctx, built, e, crown, roof, facade)
		end
		local n = #crown
		local middle = { 0, 0 }
		for _, p in ipairs(crown) do
			middle = v.add(middle, v.scale(p, 1 / n))
		end
		local street = v.unit(v.sub(crown[(front + 1) % n + 1], crown[front + 1]))
		put("roof", e.id .. "#roof", v.at(middle, roof), v.scale(v.right(street), -1))
	end
	for _, w in ipairs(windows) do
		ctx.out.place(w)
	end
	local entry = data.entry(e, ring, base, roof - base, facade.floors)
	local rooms = nil
	if frame then
		local door = plan_lib.entrance(ring, front, facade) + frame.shift
		local others = {}
		if service and service.plan then
			others[1] = service.plan
		end
		rooms = interior_build.build(ctx, e, frame, facade, inside, door, d, col, others)
	end
	if entrance then
		local kind = "main"
		if facade.shopfront and not (rooms and #rooms > 0 and rooms[1].use ~= "shop") then
			kind = "shop"
		end
		data.door(entry, entrance.at, entrance.outward, kind, entrance.width)
		data.walk(col, entrance.inside, entrance.outside, entrance.width, "door", 0)
	end
	if back_entrance then
		data.door(entry, back_entrance.at, back_entrance.outward, "service", back_entrance.width)
		data.walk(col, back_entrance.inside, back_entrance.outside, back_entrance.width, "door", 0)
	end
	if rooms and #rooms > 0 then
		entry.rooms = rooms
		entry.use = data.use_of(rooms)
	end
	col.buildings[#col.buildings + 1] = entry
	local CLEAN = {
		facade.glass,
		facade.door,
		LIT,
		CLEAR,
		-- Indoors does not weather.
		C.PLASTER,
		C.FLOOR,
		C.STEP,
		C.RAIL,
		C.WOOD,
	}
	M.plinth(d, e, facade, ring, base, others)
	d:weather(e.id, facade.weather, 0, CLEAN)
	d:emit(e.id, e.name, e.group, "near")
	M.far(e, facade, tiers, level, roof, CLEAN, others)
end

-- The kind's `plinth` (lib/building/plinth), blind where a neighbour
-- stands against the wall.
function M.plinth(d, e, facade, ring, base, others)
	plinth.draw(d, e, facade.ground, ring, base, function(p)
		return touches(others, e.id, p)
	end)
end

-- The far level export draws from the kind's `far.from_m` instead of the
-- rest: each tier's walls in their floors' colors, a strip of glass along
-- each floor, and the roof; nothing inside.
function M.far(e, facade, tiers, level, roof, clean, others)
	local d = draw.new()
	local crown = tiers[#tiers].ring
	local ground_at = M.ground_line(e, level(0))
	for t, tier in ipairs(tiers) do
		local ring = tier.ring
		local top_tier = t == #tiers
		local cap = level(tier.to)
		if facade.parapet > 0 and not (top_tier and facade.roof_shape ~= "flat") then
			cap += facade.parapet
		end
		for i = 1, #ring do
			local a, b = ring[i], ring[i % #ring + 1]
			if geo.length(a, b) >= 0.05 then
				local outward = v.scale(v.right(v.unit(v.sub(b, a))), -1)
				for floor = tier.from, tier.to - 1 do
					local wall = floor == 0 and facade.ground or facade.wall
					for k = #facade.bands, 1, -1 do
						local band = facade.bands[k]
						if floor >= (band.from or 0) and (band.to == nil or floor <= band.to) and band.wall then
							wall = band.wall
							break
						end
					end
					local low, high = level(floor), level(floor + 1)
					if floor == tier.to - 1 then
						high = cap
					end
					d:wall(wall, a, b, low, high, outward)
					-- A pane just proud of the wall in each bay, lit where the
					-- near level lights it.
					local width = geo.length(a, b)
					local along = v.unit(v.sub(b, a))
					local function proud(s)
						return v.add(v.add(a, v.scale(along, s)), v.scale(outward, 0.03))
					end
					local bays = math.max(1, math.floor(width / facade.bay))
					local bay = width / bays
					local shop = floor == 0 and facade.shopfront
					local wide = math.min(shop and bay - 0.5 or facade.window_width, bay - 0.2)
					local sill = shop and 0.4 or facade.sill
					local tall = shop and level(1) - low - 1.2 or facade.window_height
					tall = math.min(tall, level(floor + 1) - low - sill - 0.2)
					if wide > 0.2 and tall > 0.2 then
						for n = 0, bays - 1 do
							local tag = string.format("%d-%d-%d-%d", t - 1, i - 1, floor, n)
							local lit = (geo.seed(e.id .. "/" .. tag) % 1000) / 1000 < facade.lit
							local middle = (n + 0.5) * bay
							local pane = lit and LIT or facade.glass
							-- None where a neighbour stands against the wall.
							local here = v.add(a, v.scale(along, middle))
							local blind = touches(others, e.id, here)
								or (ground_at ~= nil and ground_at(here) > low + sill - 0.05)
							if not blind then
								d:wall(pane, proud(middle - wide / 2), proud(middle + wide / 2), low + sill, low + sill + tall, outward)
							end
						end
					end
				end
			end
		end
		if not top_tier then
			d:floor(facade.roof, ring, level(tier.to))
		end
	end
	if facade.roof_shape == "mansard" then
		local cap = outline.inset(crown, math.max(facade.roof_height * 0.6, 0.3))
		local high = roof + facade.roof_height
		for i = 1, #crown do
			local j = i % #crown + 1
			local out = v.scale(v.right(v.unit(v.sub(crown[j], crown[i]))), -1)
			d:quad(
				facade.roof,
				{ v.at(crown[i], roof), v.at(crown[j], roof), v.at(cap[j], high), v.at(cap[i], high) },
				{ out[1], 0.5, out[2] }
			)
		end
		d:floor(facade.roof, cap, high)
	elseif (facade.roof_shape == "gable" or facade.roof_shape == "hip") and #crown == 4 then
		roof_lib.pitched(d, crown, roof, facade)
	elseif (facade.roof_shape == "gable" or facade.roof_shape == "hip") and roof_lib.skeletal(d, crown, roof, facade) then
		-- Drawn over any footprint from its skeleton.
	else
		d:floor(facade.roof, crown, roof)
	end
	M.plinth(d, e, facade, tiers[1].ring, level(0), others)
	d:weather(e.id, facade.weather, 0, clean)
	d:emit(e.id, e.name, e.group, "far")
end

return M
