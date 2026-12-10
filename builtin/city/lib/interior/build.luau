-- Builds the floors, walls and stairs of a plan and walks it to check that
-- every room can be reached.
local C = require("interior/consts")
local P = require("interior/plan")
local S = require("interior/solids")
local shape = require("interior/shape")
local rails = require("interior/rails")
local furniture = require("interior/furniture")
local grid = require("interior/grid")
local walks = require("interior/walks")
local data = require("building/data")
local v = require("vec")
local M = {}

local function fix1(x)
	return string.format("%.1f", x)
end

-- What a plan comes to on floor `fl`: its walls, its stairs with where each ends at the back, and the points of
-- its rooms inside the floor with their uses by index.
local function view(frame, source, fl)
	local out = { walls = source.walls or {}, stairs = {}, rooms = {}, uses = {} }
	for _, s in ipairs(source.stairs or {}) do
		out.stairs[#out.stairs + 1] = { s[1], s[2], back = P.stair_back(frame, fl, s) }
	end
	for _, r in ipairs(source.rooms or {}) do
		local p = P.point(r)
		if fl.simple or geo.inside(p, fl.ring) then
			out.rooms[#out.rooms + 1] = p
			out.uses[#out.rooms] = P.use(r)
		end
	end
	return out
end

-- `door` is the front door's u in the frame. With `col` (building/data)
-- it adds each floor's walk graph and stairs to the game data, and returns
-- the rooms of every floor as the `buildings` entry lists them.
function M.build(ctx, e, frame, facade, interior, door, drawing, col)
	local w, d = frame.width, frame.depth
	local base = e.transform.translation[2]
	local plans = P.plans(frame, facade, interior, door)
	if facade.floors > 1 and plans[1] and #(plans[1].stairs or {}) == 0 then
		ctx.out.warn(
			string.format(
				"%s: no stair from the ground floor, so the floors above cannot be reached; the built-in layout needs about %.0f by %.0f m for one",
				e.id,
				C.SHAFT + 2,
				P.stair_length(facade.floor_height) + 2.5
			)
		)
	end
	local function level(floor)
		if floor == 0 then
			return base
		end
		return base + facade.ground_height + (floor - 1) * facade.floor_height
	end
	local inner = { C.SHELL, w - C.SHELL, C.SHELL, d - C.SHELL }
	-- Rooms of every floor, and the walks and rooms worked out once for each
	-- plan on each outline.
	local rooms = {}
	local walked, measured = {}, {}
	local function world(p, y)
		return frame.at(p[1], p[2], y)
	end
	-- Where one arrives on a floor: the front door, then the stair heads.
	local starts = { P.start(frame, door) }
	local holes = {}
	for floor = 0, facade.floors - 1 do
		local fl = frame.floors[floor + 1]
		local upper = frame.floors[floor + 2]
		local low, height
		if floor == 0 then
			low, height = base, facade.ground_height
		else
			low = base + facade.ground_height + (floor - 1) * facade.floor_height
			height = facade.floor_height
		end
		local thick = floor == 0 and 0.1 or C.SLAB
		if fl.simple then
			for _, r in ipairs(S.around(inner, holes)) do
				S.block(drawing, frame, C.FLOOR, r, low - thick, low + 0.02)
			end
		else
			for _, q in ipairs(shape.pieces(fl.inner, holes)) do
				S.prism(drawing, frame, C.FLOOR, q, low - thick, low + 0.02)
			end
		end
		local which = math.min(floor, #plans - 1) + 1
		local source = plans[which]
		if not source then
			break
		end
		local plan = view(frame, source, fl)
		local ceiling = low + height - C.SLAB
		for _, wall in ipairs(plan.walls) do
			for _, span in ipairs(shape.wall_spans(wall, fl)) do
				S.slab(drawing, frame, span, low, ceiling)
			end
			local way = v.unit(v.sub(wall.to, wall.from))
			for _, at in ipairs(wall.doors or {}) do
				local half = v.scale(way, C.DOOR[1] / 2)
				local middle = v.add(wall.from, v.scale(way, at))
				if ceiling - low > C.DOOR[2] then
					-- The lintel, kept inside the floor's outline like the wall.
					local spans = { { v.sub(middle, half), v.add(middle, half) } }
					if not fl.simple then
						spans = shape.clip(spans[1][1], spans[1][2], fl.ring)
					end
					for _, span in ipairs(spans) do
						S.slab(drawing, frame, span, low + C.DOOR[2], ceiling)
					end
				end
			end
		end
		-- The top floor's stairs lead nowhere and are left out.
		local climbs = floor + 1 < facade.floors
		if not climbs then
			-- A rail where no flight goes up, over the drop to the one below.
			for _, hole in ipairs(holes) do
				S.slab(drawing, frame, { { hole[1], hole[3] }, { hole[1] + C.FLIGHT, hole[3] } }, low, low + 1.1)
			end
			if interior.handrails and facade.floor_height > rails.DROP then
				for _, hole in ipairs(holes) do
					rails.opening(drawing, frame, plan, hole, low)
				end
			end
		end
		local openings = holes
		holes = {}
		local landings = {}
		for i, s in ipairs(plan.stairs) do
			landings[i] = { s[1] + C.FLIGHT / 2, s[2] + C.LANDING / 2 }
		end
		if climbs then
			for _, s in ipairs(plan.stairs) do
				local u, sv, back = s[1], s[2], s.back
				local long = P.stair_length(height)
				local fits
				if fl.simple then
					fits = not (u < C.SHELL - 0.01 or u + C.SHAFT > w - C.SHELL + 0.01 or sv + long > d - C.SHELL + 0.01)
				else
					fits = back >= sv + long - 0.01
						and shape.fits({ u, u + C.SHAFT, sv, sv + long }, fl.fit)
						and shape.fits({ u, u + C.SHAFT, sv + C.LANDING, back }, upper.fit)
				end
				if not fits then
					ctx.out.warn(
						string.format(
							"%s: the stair at [%s, %s] on floor %d does not fit inside the walls",
							e.id,
							fix1(u),
							fix1(sv),
							floor
						)
					)
					continue
				end
				S.flights(drawing, frame, { u, sv }, low, height, back)
				if col then
					local chain = {}
					for i, p in ipairs(walks.stair({ u, sv }, back, low, height)) do
						chain[i] = frame.at(p[1], p[2], p[3])
					end
					data.chain(col, chain, C.FLIGHT, "stair", floor)
				end
				if interior.handrails then
					rails.stair(drawing, frame, plan, { u, sv }, low, height, back)
				end
				holes[#holes + 1] = { u, u + C.SHAFT, sv + C.LANDING, back }
			end
		end
		local targets = {}
		for _, r in ipairs(plan.rooms) do
			targets[#targets + 1] = r
		end
		for _, l in ipairs(landings) do
			targets[#targets + 1] = l
		end
		local reached = grid.walk(frame, plan, starts, targets, {}, false, fl)
		if col then
			local key = which .. "/" .. fl.tier
			for _, p in ipairs(starts) do
				key ..= string.format("/%.2f,%.2f", p[1], p[2])
			end
			local edges = walked[key]
			if not edges then
				edges = walks.floor(frame, plan, fl, starts, targets, reached, #plan.rooms)
				walked[key] = edges
			end
			for _, edge in ipairs(edges) do
				data.walk(col, world(edge.a, low), world(edge.b, low), edge.width, edge.kind, floor)
			end
			local shape_key = which .. "/" .. fl.tier
			local found = measured[shape_key]
			if not found then
				found = walks.rooms(frame, plan, fl, plan.uses)
				measured[shape_key] = found
			end
			for _, r in ipairs(found) do
				local outline = {}
				for i, p in ipairs(r.ring) do
					local q = world(p, low)
					outline[i] = { q[1], q[3] }
				end
				rooms[#rooms + 1] = { floor = floor, use = r.use, outline = outline, area = r.area }
			end
		end
		for i, target in ipairs(targets) do
			if not reached[i] then
				ctx.out.warn(
					string.format("%s: floor %d at [%s, %s] cannot be walked to", e.id, floor, fix1(target[1]), fix1(target[2]))
				)
			end
		end
		if interior.furniture then
			for _, piece in ipairs(furniture.furnish(frame, plan, starts, targets, reached, openings, fl)) do
				S.block(drawing, frame, C.WOOD, piece.rect, low + 0.02, low + 0.02 + piece.height)
			end
		end
		-- Next floor is entered at the head of each stair that was reached.
		local rooms = #plan.rooms
		local first = starts[1]
		starts = {}
		for i, l in ipairs(landings) do
			if climbs and reached[rooms + i] then
				starts[#starts + 1] = l
			end
		end
		local id = e.id .. "#lamp" .. floor
		local lamp
		if fl.simple then
			lamp = frame.at(math.clamp(door, 1, w - 1), d / 2, ceiling - 0.3)
		else
			local p = targets[1] or first or P.start(frame, door)
			lamp = frame.at(p[1], p[2], ceiling - 0.3)
		end
		ctx.out.entity({
			id = id,
			name = id,
			group = e.group,
			kind = {
				type = "light",
				color = { 1, 0.9, 0.75 },
				intensity = 3000,
				range = math.max(w, d),
			},
			transform = { translation = lamp },
		})
	end
	-- The ceilings under the roof and under each step back.
	if frame.simple then
		local roof = base + facade.ground_height + (facade.floors - 1) * facade.floor_height
		local ceiling = roof - 0.05
		drawing:quad(C.PLASTER, {
			frame.at(C.SHELL, C.SHELL, ceiling),
			frame.at(w - C.SHELL, C.SHELL, ceiling),
			frame.at(w - C.SHELL, d - C.SHELL, ceiling),
			frame.at(C.SHELL, d - C.SHELL, ceiling),
		}, { 0, -1, 0 })
		return rooms
	end
	for floor = 0, facade.floors - 1 do
		local fl, up = frame.floors[floor + 1], frame.floors[floor + 2]
		if up == nil or up.tier ~= fl.tier then
			local y = level(floor + 1) - 0.05
			local ring = fl.inner
			for _, t in ipairs(geo.triangulate(ring)) do
				local a, b, c = ring[t[1]], ring[t[2]], ring[t[3]]
				drawing:triangle(
					C.PLASTER,
					{ frame.at(a[1], a[2], y), frame.at(b[1], b[2], y), frame.at(c[1], c[2], y) },
					{ 0, -1, 0 }
				)
			end
		end
	end
	return rooms
end

return M
