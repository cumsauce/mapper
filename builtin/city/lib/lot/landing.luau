-- Where a waterfront's land meets the water, besides a quay wall
-- (lib/lot/waterfront): beaches and banks shelving into the water, and
-- wooden jetties reaching out over it.
--
--   local landing = require("lot/landing")
--   landing.SHELF                 the shelf styles: beach (sand), natural (grass)
--   landing.styled() -> {{ring, shore}}
--       the water grounds that give their own `shore` style
--   landing.style_of(run, styled, default) -> style
--       the style of the water ground a shore run faces, else `default`
--   landing.shelf(F, ring, run, style, waters, level, grades, water, quayside)
--       a beach or bank ground along a run; terrain grading capsules into
--       `grades` (for terrain.level)
--   landing.jetties(F, ring, run, water, waters, level, g, middle)
--       jetties along a run (F.args.jetties meters apart), their walks in
--       ground `g`'s walks, joined to the promenade's `middle` walk
local v = require("vec")
local shore = require("lot/shore")

local M = {}

local SHORT = shore.SHORT
-- Shelves by style: surface, meters out past the water's edge, meters
-- under the water at the far edge, and the ground's name.
local SHELF = {
	beach = { surface = "sand", out = 8, below = 1.5, name = "Beach" },
	natural = { surface = "grass", out = 3, below = 0.6, name = "Bank" },
}
M.SHELF = SHELF
-- Jetties: deck width, meters between finger piers and their width, and
-- meters kept clear of the block's edge.
local JETTY_WIDTH, FINGER_EVERY, FINGER_WIDTH, CLEAR = 2.4, 6, 1.2, 2
-- Meters of open water kept between a jetty (or finger) and another, and the
-- share of the open water ahead of it a jetty may take.
local JETTY_GAP, OPEN_SHARE = 4, 0.4

-- The water grounds that set their own shore style: plan rings and styles.
function M.styled()
	local out = {}
	for _, e in map.list("ground") do
		if e.kind.surface == "water" and e.kind.shore ~= nil then
			local ring = {}
			for i, p in e.kind.outline do
				local w = geo.transform(p, e.transform)
				ring[i] = { w[1], w[3] }
			end
			out[#out + 1] = { ring = ring, shore = e.kind.shore }
		end
	end
	return out
end

-- The style of a shore run: that of the water ground it faces, if that
-- gives one, else the fill's.
function M.style_of(run, styled, default)
	local total = shore.length(run)
	for _, share in { 0.5, 0.25, 0.75 } do
		local p, d = shore.along(run, total * share)
		local probe = v.add(p, v.scale(v.right(d), SHORT + 1))
		for _, w in styled do
			if geo.inside(probe, w.ring) then
				return w.shore
			end
		end
	end
	return default
end

-- A beach or bank along a shore run: a ground from the run out over the
-- water, clipped to the block and to the water's side of the quay line
-- (`quayside`), its outline sloping from the promenade's
-- edge to `below` meters under the water. Its terrain grading capsules go
-- in `grades`.
function M.shelf(F, ring, run, style, waters, level, grades, water, quayside)
	local spec = SHELF[style]
	local reach = SHORT + spec.out
	for _, half in shore.opened(run) do
		if #half < 2 or shore.length(half) < 1 then
			continue
		end
		-- The run turned round has the water on its left: offset to it.
		local back = shore.reversed(half)
		local outer = shore.offset(back, reach)
		local strip = table.clone(half)
		for _, p in outer do
			strip[#strip + 1] = p
		end
		local function heights(p)
			local q, d = shore.nearest(half, p)
			local top = F.height(q) + 0.08
			local water_y = shore.surface_near(waters, level, q) or (top - 2)
			local bottom = math.min(water_y - spec.below, top - 0.2)
			return top + (bottom - top) * math.clamp(d / reach, 0, 1)
		end
		local clipped = geo.boolean(geo.boolean({ strip }, { ring }, "intersection"), quayside, "intersection")
		for _, piece in clipped do
			if geo.area(piece) > 1 then
				local kind = F.ground(piece, 0.08, spec.surface, 0, 0, 0, false, { drape = false })
				-- Its own outline: the piece's corners at the slope's heights.
				local outline = {}
				for i, p in piece do
					outline[i] = { p[1], heights(p), p[2] }
				end
				kind.outline = outline
				kind.lift, kind.ease = nil, nil
				F.add(kind, spec.name, 0)
			end
		end
		-- Grade the terrain under it: capsules square to the shore, kept
		-- clear of the block's edge.
		local total = shore.length(half)
		local s = 1
		while s < total and #grades < 2000 do
			local p, d = shore.along(half, s)
			local far = v.add(p, v.scale(v.right(d), reach))
			local wet = shore.in_water(water, far)
			if wet and shore.to_ring(ring, p) > 4 and shore.to_ring(ring, far) > 4 and geo.inside(far, ring) then
				grades[#grades + 1] = {
					a = { p[1], heights(p), p[2] },
					b = { far[1], heights(far), far[2] },
					half = 1.2,
				}
			end
			s += 2
		end
	end
end

-- Jetties along a shore run, `spacing` meters apart: each a `jetty` entity
-- and walks in `g`'s walks, joined to the promenade's `middle` walk.
function M.jetties(F, ring, run, water, waters, level, g, middle)
	local spacing = F.args.jetties
	local marina = F.args.marina == true
	local long = F.args.jetty_length or (if marina then 30 else 15)
	local total = shore.length(run)
	local usable = total - 12
	if usable < 0 then
		return
	end
	local count = math.floor(usable / spacing) + 1
	local finger = math.min(8, (spacing - JETTY_WIDTH - 4) / 2)
	local function clear(p, wide)
		return geo.inside(p, ring) and shore.to_ring(ring, p) > wide / 2 + CLEAR and shore.in_water(water, p)
	end
	-- Decks already laid, as segments: a jetty keeps this far from them, so
	-- jetties from facing shores never meet.
	local laid = {}
	local function apart(p, wide)
		for _, seg in laid do
			local _, gap = shore.nearest(seg.points, p)
			if gap < (wide + seg.width) / 2 + JETTY_GAP then
				return false
			end
		end
		return true
	end
	for k = 1, count do
		local s = 6 + usable / 2 + (k - 1 - (count - 1) / 2) * spacing
		local p, d = shore.along(run, s)
		local out = v.right(d)
		local root = v.add(p, v.scale(out, 0.3))
		-- How far the open water runs ahead: a jetty takes at most
		-- `OPEN_SHARE` of it, so one from the far shore has room too.
		-- (the water itself: the block's edge is no far shore).
		local open, t = 0, SHORT + 1
		while t <= 2000 and shore.in_water(water, v.add(root, v.scale(out, t))) do
			open = t
			t += 1
		end
		local most = math.min(long, open * OPEN_SHARE)
		-- As far out as the water stays open, inside the block and clear of
		-- the decks already laid.
		local reach
		reach, t = 0, SHORT + 1
		while t <= most + 1e-6 do
			local q = v.add(root, v.scale(out, t))
			if not clear(q, JETTY_WIDTH) or not apart(q, JETTY_WIDTH) then
				break
			end
			reach = t
			t += 1
		end
		if reach < 6 or not geo.inside(root, ring) then
			continue
		end
		local tip = v.add(root, v.scale(out, reach))
		local top = F.height(p) + 0.1
		local water_y = shore.surface_near(waters, level, p) or (top - 2)
		local main = { root }
		local fingers, finger_walks = {}, {}
		if marina and finger >= 3 then
			local at = SHORT + 5
			while at <= reach - 2 do
				local q = v.add(root, v.scale(out, at))
				local sides = {}
				for _, sign in { -1, 1 } do
					local across = v.scale(v.right(out), sign)
					local fine = true
					for _, m in { 1, finger / 2, finger } do
						local f = v.add(q, v.scale(across, JETTY_WIDTH / 2 + m))
						if not clear(f, FINGER_WIDTH) or not apart(f, FINGER_WIDTH) then
							fine = false
						end
					end
					if fine then
						sides[#sides + 1] = sign
						local tip_ = v.add(q, v.scale(across, JETTY_WIDTH / 2 + finger))
						finger_walks[#finger_walks + 1] = {
							points = { q, tip_ },
							width = FINGER_WIDTH,
							kind = "jetty",
							deck = top,
						}
					end
				end
				if #sides > 0 then
					main[#main + 1] = q
					fingers[#fingers + 1] = {
						at = at,
						length = finger,
						side = if #sides == 2 then "both" elseif sides[1] < 0 then "left" else "right",
						width = FINGER_WIDTH,
					}
				end
				at += FINGER_EVERY
			end
		end
		main[#main + 1] = tip
		laid[#laid + 1] = { points = { root, tip }, width = JETTY_WIDTH }
		for _, w in finger_walks do
			laid[#laid + 1] = { points = w.points, width = FINGER_WIDTH }
		end
		F.add({
			type = "jetty",
			points = { root, tip },
			width = JETTY_WIDTH,
			deck = top,
			spacing = 3,
			depth = math.clamp(top - water_y + 4, 1, 40),
			fingers = if #fingers > 0 then fingers else nil,
		}, "Jetty", 0)
		-- The walks: from the promenade's middle walk to the root, the deck,
		-- the fingers.
		if #g.walks < 190 then
			g.walks[#g.walks + 1] = { points = main, width = JETTY_WIDTH, kind = "jetty", deck = top }
			for _, w in finger_walks do
				g.walks[#g.walks + 1] = w
			end
			if middle and #middle >= 2 and #middle < 200 then
				local best, at, index = math.huge, nil, 1
				for i = 1, #middle - 1 do
					local q, gap_ = shore.nearest({ middle[i], middle[i + 1] }, root)
					if gap_ < best then
						best, at, index = gap_, q, i
					end
				end
				if at then
					local join = at
					if v.length(v.sub(at, middle[index])) < 1e-3 then
						join = middle[index]
					elseif v.length(v.sub(at, middle[index + 1])) < 1e-3 then
						join = middle[index + 1]
					else
						table.insert(middle, index + 1, at)
					end
					g.walks[#g.walks + 1] = {
						points = { { join[1], join[2] }, root },
						width = JETTY_WIDTH,
						kind = "footpath",
						deck = top,
					}
				end
			end
		end
	end
end

return M
