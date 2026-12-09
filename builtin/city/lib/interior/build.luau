-- Builds the floors, walls and stairs of a plan and walks it to check that
-- every room can be reached.
local C = require("interior/consts")
local P = require("interior/plan")
local S = require("interior/solids")
local rails = require("interior/rails")
local furniture = require("interior/furniture")
local grid = require("interior/grid")
local v = require("vec")
local M = {}

local function fix1(x)
	return string.format("%.1f", x)
end

-- `door` is the front door's distance along the front wall.
function M.build(ctx, e, frame, facade, interior, door, drawing)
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
	local inner = { C.SHELL, w - C.SHELL, C.SHELL, d - C.SHELL }
	-- Where one arrives on a floor: the front door, then the stair heads.
	local starts = { { door, C.SHELL + C.BODY + 0.15 } }
	local holes = {}
	for floor = 0, facade.floors - 1 do
		local low, height
		if floor == 0 then
			low, height = base, facade.ground_height
		else
			low = base + facade.ground_height + (floor - 1) * facade.floor_height
			height = facade.floor_height
		end
		local thick = floor == 0 and 0.1 or C.SLAB
		for _, r in ipairs(S.around(inner, holes)) do
			S.block(drawing, frame, C.FLOOR, r, low - thick, low + 0.02)
		end
		local plan = plans[math.min(floor, #plans - 1) + 1]
		if not plan then
			break
		end
		local ceiling = low + height - C.SLAB
		for _, wall in ipairs(plan.walls or {}) do
			for _, span in ipairs(P.solid(wall)) do
				S.slab(drawing, frame, span, low, ceiling)
			end
			local way = v.unit(v.sub(wall.to, wall.from))
			for _, at in ipairs(wall.doors or {}) do
				local half = v.scale(way, C.DOOR[1] / 2)
				local middle = v.add(wall.from, v.scale(way, at))
				if ceiling - low > C.DOOR[2] then
					S.slab(drawing, frame, { v.sub(middle, half), v.add(middle, half) }, low + C.DOOR[2], ceiling)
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
		for i, s in ipairs(plan.stairs or {}) do
			landings[i] = { s[1] + C.FLIGHT / 2, s[2] + C.LANDING / 2 }
		end
		if climbs then
			for _, s in ipairs(plan.stairs or {}) do
				local u, sv = s[1], s[2]
				if
					u < C.SHELL - 0.01
					or u + C.SHAFT > w - C.SHELL + 0.01
					or sv + P.stair_length(height) > d - C.SHELL + 0.01
				then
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
				S.flights(drawing, frame, { u, sv }, low, height)
				if interior.handrails then
					rails.stair(drawing, frame, plan, { u, sv }, low, height)
				end
				holes[#holes + 1] = { u, u + C.SHAFT, sv + C.LANDING, d - C.SHELL }
			end
		end
		local targets = {}
		for _, r in ipairs(plan.rooms or {}) do
			targets[#targets + 1] = r
		end
		for _, l in ipairs(landings) do
			targets[#targets + 1] = l
		end
		local reached = grid.walk(frame, plan, starts, targets, {})
		for i, target in ipairs(targets) do
			if not reached[i] then
				ctx.out.warn(
					string.format("%s: floor %d at [%s, %s] cannot be walked to", e.id, floor, fix1(target[1]), fix1(target[2]))
				)
			end
		end
		if interior.furniture then
			for _, piece in ipairs(furniture.furnish(frame, plan, starts, targets, reached, openings)) do
				S.block(drawing, frame, C.WOOD, piece.rect, low + 0.02, low + 0.02 + piece.height)
			end
		end
		-- Next floor is entered at the head of each stair that was reached.
		local rooms = #(plan.rooms or {})
		starts = {}
		for i, l in ipairs(landings) do
			if climbs and reached[rooms + i] then
				starts[#starts + 1] = l
			end
		end
		local id = e.id .. "#lamp" .. floor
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
			transform = { translation = frame.at(math.clamp(door, 1, w - 1), d / 2, ceiling - 0.3) },
		})
	end
	-- The top floor's ceiling, under the roof.
	local roof = base + facade.ground_height + (facade.floors - 1) * facade.floor_height
	local ceiling = roof - 0.05
	drawing:quad(C.PLASTER, {
		frame.at(C.SHELL, C.SHELL, ceiling),
		frame.at(w - C.SHELL, C.SHELL, ceiling),
		frame.at(w - C.SHELL, d - C.SHELL, ceiling),
		frame.at(C.SHELL, d - C.SHELL, ceiling),
	}, { 0, -1, 0 })
end

return M
