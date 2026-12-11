-- Steps where a ground's walk climbs too steeply to be walked as a slope:
-- each such stretch becomes a flight of level stone treads, each one clear
-- of the ground under it, from the foot of the climb to its head.
--
--   local steps = require("lot/steps")
--   steps.STEEP                         the grade (rise per meter) a walk climbs as steps
--   steps.draw(d, walks, plan, height)  plan(q) turns a local [x, z] into a world plan
--       point, height(p) gives the ground's drawn height at one
local vec = require("@std/vec")

local M = {}

-- Steeper than this a walk is stepped.
local STEEP = 0.25
M.STEEP = STEEP
-- A riser's usual height, and the shortest tread.
local RISER, TREAD = 0.17, 0.28
-- The steepest comfortable flight.
local PITCH = RISER / TREAD
-- The highest riser where the ground forces one.
local HIGHEST = 0.19
-- Meters between the heights sampled along a walk.
local SAMPLE = 0.5
-- Walks that are driven, decked or level by design are never stepped.
local SKIP = { aisle = true, jetty = true }
local STONE = "#a8a296"

local function lerp(a, b, t)
	return { a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t }
end

-- The stretches of `a`→`b` (lengths along it) climbing steeper than STEEP.
local function stretches(a, b, height)
	local length = vec.length(vec.sub(b, a))
	local n = math.max(1, math.ceil(length / SAMPLE))
	local hs = {}
	for i = 0, n do
		hs[i] = height(lerp(a, b, i / n))
	end
	local found = {}
	local open = nil
	for i = 1, n do
		local steep = math.abs(hs[i] - hs[i - 1]) / (length / n) > STEEP
		local s = (i - 1) / n * length
		if steep and not open then
			-- A level gap of under a meter joins two stretches.
			local last = found[#found]
			if last and s - last[2] < 1 then
				open = table.remove(found)
			else
				open = { s, s }
			end
		end
		if steep then
			open[2] = i / n * length
		elseif open then
			found[#found + 1] = open
			open = nil
		end
	end
	if open then
		found[#found + 1] = open
	end
	return found, length
end

-- One flight from `foot` up to `head` (plan points), `half` wide.
local function flight(d, foot, head, half, height)
	local along = vec.sub(head, foot)
	local length = vec.length(along)
	local dir = vec.unit(along)
	local right = vec.right(dir)
	local low, high = height(foot), height(head)
	local rise = high - low
	local n = math.max(2, math.min(math.ceil(rise / RISER), math.floor(length / TREAD)))
	local run = length / n
	local treads = {}
	for k = 1, n do
		local s0, s1 = (k - 1) * run, k * run
		local p0, p1 = vec.add(foot, vec.scale(dir, s0)), vec.add(foot, vec.scale(dir, s1))
		local corners = {
			vec.add(p0, vec.scale(right, -half)),
			vec.add(p0, vec.scale(right, half)),
			vec.add(p1, vec.scale(right, half)),
			vec.add(p1, vec.scale(right, -half)),
		}
		local gmin, gmax = math.huge, -math.huge
		for _, q in { corners[1], corners[2], corners[3], corners[4], p0, p1, lerp(p0, p1, 0.5) } do
			local h = height(q)
			gmin, gmax = math.min(gmin, h), math.max(gmax, h)
		end
		treads[k] = { corners = corners, low = gmin, top = math.max(low + rise * k / n, gmax + 0.04) }
	end
	-- From the head down, no riser over HIGHEST: where the ground bulges
	-- over the line, the treads below it rise to meet it gradually.
	for k = n - 1, 1, -1 do
		treads[k].top = math.max(treads[k].top, treads[k + 1].top - HIGHEST)
	end
	local below = low
	for _, t in treads do
		local corners, top, bottom = t.corners, math.max(t.top, below), t.low - 0.15
		d:floor(STONE, corners, top)
		if top > below + 0.005 then
			d:wall(STONE, corners[1], corners[2], math.min(below, bottom), top, vec.scale(dir, -1))
		end
		d:wall(STONE, corners[2], corners[3], bottom, top, right)
		d:wall(STONE, corners[3], corners[4], bottom, top, dir)
		d:wall(STONE, corners[4], corners[1], bottom, top, vec.scale(right, -1))
		below = top
	end
end

function M.draw(d, walks, plan, height)
	for _, w in walks or {} do
		if SKIP[w.kind] or w.deck ~= nil then
			continue
		end
		local half = (w.width or 2) / 2
		for i = 1, #w.points - 1 do
			local a, b = plan(w.points[i]), plan(w.points[i + 1])
			local found, length = stretches(a, b, height)
			for _, s in found do
				if s[2] - s[1] >= 0.8 then
					local p, q = lerp(a, b, s[1] / length), lerp(a, b, s[2] / length)
					local up = true
					if height(p) > height(q) then
						p, q = q, p
						up = false
					end
					-- Too steep for comfortable stairs: the flight is built
					-- out from the foot of the climb along the walk, standing
					-- on its own walls over the lower ground.
					local run = vec.length(vec.sub(q, p))
					local need = (height(q) - height(p)) / PITCH
					if need > run then
						-- How far the walk goes on past the foot.
						local room = if up then s[1] else length - s[2]
						local out = math.min(need - run, room)
						p = vec.add(p, vec.scale(vec.unit(vec.sub(p, q)), out))
					end
					flight(d, p, q, half, height)
				end
			end
		end
	end
end

return M
