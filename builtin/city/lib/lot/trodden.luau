-- What people walking leave on a ground: its `walks` (local plan polylines
-- with a width and a kind) as segments of the walk graph, and as `paths`
-- wear in its surface recipe (trodden lines, as worn as `age`, 0 to 1).
--
--   local trodden = require("lot/trodden")
--   trodden.wear(walks, plan, localp, age) -> {WearPath}?   at most 32, longest first
--   trodden.segments(walks, plan, height, owner) -> {Walk}?
--       plan(q) turns a local [x, z] into a world plan point, localp(p) a
--       world plan point into surface coordinates, height(p) the ground's
--       height at a world plan point; it is also given the walk and the
--       local point, as height(p, walk, q), so a walk can lie off the ground.
local M = {}

-- The engine reads this many wear paths of a recipe.
local MOST = 32

function M.wear(walks, plan, localp, age)
	age = age or 0.3
	local found = {}
	for _, w in walks or {} do
		-- Aisles are driven, not trodden; jetty decks are planks.
		if w.kind == "aisle" or w.kind == "jetty" then
			continue
		end
		local half = (w.width or 2) / 2
		for i = 1, #w.points - 1 do
			local a, b = localp(plan(w.points[i])), localp(plan(w.points[i + 1]))
			found[#found + 1] = { a = a, b = b, half = half, length = geo.length(a, b) }
		end
	end
	table.sort(found, function(x, y)
		return x.length > y.length
	end)
	local out = {}
	for i = 1, math.min(#found, MOST) do
		local f = found[i]
		-- Smoothed and darkened down the middle, the setts' joints scuffed.
		out[i] = {
			a = f.a,
			b = f.b,
			half = f.half,
			grime = 0.3 * age,
			polish = 0.35 * age,
			sink = 0.004 * age,
			scuff = 0.6,
			mottle = 0.4,
		}
	end
	if #out == 0 then
		return nil
	end
	return out
end

function M.segments(walks, plan, height, owner)
	local out = {}
	for _, w in walks or {} do
		local width, kind = w.width or 2, w.kind or "footpath"
		for i = 1, #w.points - 1 do
			local qa, qb = w.points[i], w.points[i + 1]
			local a, b = plan(qa), plan(qb)
			out[#out + 1] = {
				a = { a[1], height(a, w, qa), a[2] },
				b = { b[1], height(b, w, qb), b[2] },
				width = width,
				kind = kind,
				owner = owner,
			}
		end
	end
	if #out == 0 then
		return nil
	end
	return out
end

return M
