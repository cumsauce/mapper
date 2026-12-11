-- The layout of a footbridge for the `road_footbridge` op: plain additive
-- brushes (boxes) in a group, placeholders a game replaces.
--
--   local footbridge = require("ops/footbridge")
--   footbridge.build(args) -> {NewEntity}   the deck, piers, rails and steps
--
-- Frame: `a` runs along the deck (heading `h`, degrees from +Z toward +X),
-- `b` across it to the right. Each part is a box between `a`, `b` and height
-- ranges; no two share a face pointing the same way, so none z-fights: the
-- deck, the piers under it, the steps and the rails stack or sit side by
-- side, never inside each other.
local net = require("ops/net")
local query = require("ops/query")
local presets = require("road/presets")

local M = {}

local DECK = 0.4 -- meters thick
local RAIL = 1.1 -- meters tall, 0.06 thick
local RISER, TREAD = 0.17, 0.3
local LANDING = 0.5 -- deck past the sidewalk's outer edge
local CONCRETE, PIER, STEEL, STEP = "#9a9a96", "#77776f", "#4d4d52", "#8a8a86"

-- The road, the distance from the plan point to its axis, the axis point
-- (with its height) and the direction there as {x, z} unit.
local function locate(over)
	if type(over) == "string" then
		local points = query.path(over) or net.fail(`\`{over}\` is not a road between two intersections`)
		local total = 0
		for i = 2, #points do
			total += math.sqrt((points[i][1] - points[i - 1][1]) ^ 2 + (points[i][3] - points[i - 1][3]) ^ 2)
		end
		local want, run = total / 2, 0
		for i = 2, #points do
			local a, b = points[i - 1], points[i]
			local len = math.sqrt((b[1] - a[1]) ^ 2 + (b[3] - a[3]) ^ 2)
			if run + len >= want and len > 0 then
				local t = (want - run) / len
				return map.get(over), {
					a[1] + (b[1] - a[1]) * t,
					a[2] + (b[2] - a[2]) * t,
					a[3] + (b[3] - a[3]) * t,
				}, { (b[1] - a[1]) / len, (b[3] - a[3]) / len }
			end
			run += len
		end
		net.fail(`\`{over}\` has no length`)
	end
	local best
	for _, path in query.paths() do
		local d, seg, at = geo.nearest(path.points, over)
		if best == nil or d < best.d then
			best = { d = d, seg = seg, at = at, path = path }
		end
	end
	if best == nil then
		net.fail("there are no roads")
	end
	local points = best.path.points
	local i = math.max(1, math.min(#points - 1, math.floor(best.seg) + 1))
	local a, b = points[i], points[i + 1]
	local len = math.sqrt((b[1] - a[1]) ^ 2 + (b[3] - a[3]) ^ 2)
	if len == 0 then
		net.fail("the road there has no direction")
	end
	return best.path.entity, best.at, { (b[1] - a[1]) / len, (b[3] - a[3]) / len }
end

-- Entities for a footbridge `args.id` (see ops/road_footbridge.md).
function M.build(args)
	local width = args.width or 3
	local clearance = args.clearance or 5.2
	local road, at, dir = locate(args.over)
	local profile = presets.profile(road.kind.profile)
	-- Half the road's width out to the sidewalks' outer edges.
	local half = presets.width(profile) / 2 + profile.sidewalk
	-- The deck's heading: square to the road unless given.
	local h = if args.across then math.rad(args.across) else math.atan2(-dir[2], dir[1])
	local da, dz = math.sin(h), math.cos(h)
	-- Square to the road, its half length is `half`; slanting it needs more.
	local square = math.abs(da * -dir[2] + dz * dir[1])
	if square < 0.2 then
		net.fail("`across` runs along the road, not over it")
	end
	local reach = (half + width / 2 * math.sqrt(1 - square * square) + LANDING) / square
	local right = { dz, -da }
	local y0 = at[2]
	local bottom = y0 + clearance
	local top = bottom + DECK
	local group = args.id
	local parts = {}

	-- A box over the ranges `a0..a1` along the deck, `b0..b1` across it and
	-- `y0..y1`, from the bridge's middle.
	local function box(name, material, a0, a1, b0, b1, lo, hi)
		if hi - lo < 0.001 or a1 - a0 < 0.001 or b1 - b0 < 0.001 then
			return
		end
		local a, b = (a0 + a1) / 2, (b0 + b1) / 2
		parts[#parts + 1] = {
			id = `{group}-{name}`,
			name = `{group} {name}`,
			group = group,
			transform = {
				translation = {
					at[1] + da * a + right[1] * b,
					(lo + hi) / 2,
					at[3] + dz * a + right[2] * b,
				},
				rotation = { 0, h, 0 },
				scale = { 1, 1, 1 },
			},
			kind = {
				type = "brush",
				operation = "add",
				size = { b1 - b0, hi - lo, a1 - a0 },
				material = material,
			},
		}
	end

	local w = width / 2
	box("deck", CONCRETE, -reach, reach, -w, w, bottom, top)
	for i, side in { -1, 1 } do
		local b0, b1 = if side < 0 then -w else w - 0.06, if side < 0 then -w + 0.06 else w
		box(`rail-deck-{i}`, STEEL, -reach, reach, b0, b1, top, top + RAIL)
	end

	-- The way people walk it, ground to ground: down each end's steps and along the deck.
	local route = {}
	local function walk_at(a, y)
		route[#route + 1] = { at[1] + da * a, y, at[3] + dz * a }
	end
	for end_i, sign in { -1, 1 } do
		local edge = sign * reach
		local x, z = at[1] + da * edge, at[3] + dz * edge
		local ground = terrain.ground(x, z) or y0
		ground = math.min(ground, bottom - 0.5)
		-- A pier under the deck's end, set in from its sides.
		local lo, hi = math.min(edge, edge - sign * 0.7), math.max(edge, edge - sign * 0.7)
		box(`pier-{end_i}`, PIER, lo, hi, -w + 0.3, w - 0.3, ground, bottom)
		-- Steps down from the deck's end to the ground.
		local climb = top - ground
		local count = math.max(2, math.ceil(climb / RISER))
		local tread = if args.rise then args.rise / count else TREAD
		local drop = climb / count
		local flight = {}
		flight[#flight + 1] = { edge, top }
		for j = 1, count - 1 do
			flight[#flight + 1] = { edge + sign * (j - 0.5) * tread, top - j * drop }
			local near = edge + sign * (j - 1) * tread
			local far = edge + sign * j * tread
			local a0, a1 = math.min(near, far), math.max(near, far)
			local step = top - j * drop
			box(`step-{end_i}-{j}`, STEP, a0, a1, -w, w, ground, step)
			box(`rail-{end_i}-{j}-1`, STEEL, a0, a1, -w, -w + 0.06, step, step + RAIL)
			box(`rail-{end_i}-{j}-2`, STEEL, a0, a1, w - 0.06, w, step, step + RAIL)
		end
		flight[#flight + 1] = { edge + sign * (count - 0.5) * tread, ground }
		if sign < 0 then
			-- From the ground up to the deck.
			for k = #flight, 1, -1 do
				walk_at(flight[k][1], flight[k][2])
			end
		else
			for k = 1, #flight do
				walk_at(flight[k][1], flight[k][2])
			end
		end
	end
	parts[#parts + 1] = {
		id = `{group}-walk`,
		name = `{group} walk`,
		group = group,
		transform = { translation = { 0, 0, 0 }, rotation = { 0, 0, 0 }, scale = { 1, 1, 1 } },
		kind = { type = "walkway", points = route, width = width, kind = "bridge" },
	}
	return parts
end

return M
