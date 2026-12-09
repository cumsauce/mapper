-- A grid of streets laid over the ground (the `road_grid` op, and the roads
-- of `city_grid`). Lines run north-south at the `xs` and east-west at the `zs`,
-- stick out `overhang` meters past the outermost, and cross at every pair.
-- Heights are set where they cross, not draped: each is the terrain's
-- (smoothed over a block) and then eased so no street between two crossings
-- is steeper than `max_grade`, which keeps the roads one network with a
-- level intersection at every crossing.
--   local grid = require("ops/grid")
--   grid.lines(args)  -> xs, zs        the coordinates the arguments describe
--   grid.heights(args, xs, zs) -> y[i][j]   crossing heights, i along x, j along z
--   grid.roads(args)  -> xs, zs        draws it
local net = require("ops/net")
local presets = require("road/presets")
local control = require("ops/control")

local M = {}

local function spaced(count, spacing, center)
	local out = {}
	for i = 1, count do
		out[i] = center + (i - (count + 1) / 2) * spacing
	end
	return out
end

function M.lines(args)
	local center = args.center or { 0, 0 }
	local count = args.lines or { 5, 5 }
	local spacing = args.spacing or 90
	local sx, sz = spacing, spacing
	if type(spacing) == "table" then
		sx, sz = spacing[1], spacing[2]
	end
	local xs = args.xs or spaced(count[1], sx, center[1])
	local zs = args.zs or spaced(count[2], sz, center[2])
	if #xs < 2 or #zs < 2 then
		net.fail("a grid needs at least two lines each way")
	end
	return xs, zs
end

-- How steep a grade the eased heights may have between two crossings so the
-- finished road (curves round its level crossings) stays within `max_grade`.
local EASE = 0.55

function M.heights(args, xs, zs)
	local land = args.terrain
	local grade = (args.max_grade or 0.07) * EASE
	local base = args.height or 0
	local y = {}
	for i, x in xs do
		y[i] = {}
		for j, z in zs do
			if land then
				local reach = 0.45 * math.min(math.abs((xs[math.min(i + 1, #xs)] - xs[math.max(i - 1, 1)])) / 2, math.abs((zs[math.min(j + 1, #zs)] - zs[math.max(j - 1, 1)])) / 2)
				local total, n = 0, 0
				for dx = -reach, reach, 8 do
					for dz = -reach, reach, 8 do
						local g = terrain.ground(x + dx, z + dz)
						if g then
							total += g
							n += 1
						end
					end
				end
				y[i][j] = if n > 0 then total / n else base
			else
				y[i][j] = base
			end
		end
	end
	-- Share each excess between the two crossings until none is left.
	for _ = 1, 400 do
		local moved = false
		for i = 1, #xs do
			for j = 1, #zs do
				for _, step in { { 1, 0 }, { 0, 1 } } do
					local a, b = i + step[1], j + step[2]
					if a <= #xs and b <= #zs then
						local run = math.sqrt((xs[a] - xs[i]) ^ 2 + (zs[b] - zs[j]) ^ 2)
						local rise = y[a][b] - y[i][j]
						local excess = math.abs(rise) - grade * run
						if excess > 0.01 then
							local sign = if rise > 0 then 1 else -1
							y[i][j] += sign * excess / 2
							y[a][b] -= sign * excess / 2
							moved = true
						end
					end
				end
			end
		end
		if not moved then
			break
		end
	end
	return y
end

local function profile_of(args, name)
	local profile = presets.preset(name) or net.fail(`no road preset \`{name}\``)
	for key, value in args.profile or {} do
		profile[key] = value
	end
	return presets.profile(profile)
end

local function listed(list, x)
	for _, c in list or {} do
		if math.abs(c - x) < 0.5 then
			return true
		end
	end
	return false
end

function M.roads(args)
	if args.id == nil or args.id == "" then
		net.fail("a grid needs an id")
	end
	local xs, zs = M.lines(args)
	local y = M.heights(args, xs, zs)
	local over = args.overhang or 40
	local grade = args.max_grade or 0.07
	local street = args.preset or "street"
	local main = args.main_preset or "avenue"
	local function draw(id, points, name)
		net.draw({
			id = id,
			points = points,
			profile = profile_of(args, name),
			radius = args.radius or 30,
			spiral = args.spiral or 12,
			snap = 3,
			drape = false,
			max_grade = grade,
		})
	end
	for i, x in xs do
		local points = { { x, y[i][1], zs[1] - over } }
		for j, z in zs do
			points[#points + 1] = { x, y[i][j], z }
		end
		points[#points + 1] = { x, y[i][#zs], zs[#zs] + over }
		draw(`{args.id}-x{math.floor(x + 0.5)}`, points, if listed(args.main_x, x) then main else street)
	end
	for j, z in zs do
		local points = { { xs[1] - over, y[1][j], z } }
		for i, x in xs do
			points[#points + 1] = { x, y[i][j], z }
		end
		points[#points + 1] = { xs[#xs] + over, y[#xs][j], z }
		draw(`{args.id}-z{math.floor(z + 0.5)}`, points, if listed(args.main_z, z) then main else street)
	end
	local junction = args.junction or "none"
	if junction ~= "none" or args.roundabouts then
		for i = 2, #xs - 1 do
			for j = 2, #zs - 1 do
				local at = { xs[i], zs[j] }
				local round = false
				for _, r in args.roundabouts or {} do
					if math.abs(r[1] - at[1]) < 0.5 and math.abs(r[2] - at[2]) < 0.5 then
						round = true
					end
				end
				if round then
					control({ at = at, control = "roundabout", island_radius = args.island_radius })
				elseif junction ~= "none" then
					control({ at = at, control = junction })
				end
			end
		end
	end
	return xs, zs, y
end

return M
