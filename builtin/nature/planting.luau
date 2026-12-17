-- Generator for the `planting` kind: plants placed by rule over an area (an
-- outline, less its holes) or along a line (points: a hedge, an avenue), and
-- over any further `parts`, each an area or a line.
-- Species come from the catalogue in lib/plants/species (placeholders drawn
-- once as pieces, or a species' own prefab or asset; named mixes from the
-- plugins' mixes.json); lib/plants/scatter spaces them (seeded blue noise in
-- an area, slots along a line) and lib/plants/site keeps them clear of what
-- the plugins' keep_clear.json declares and seats each on what their
-- stand_on.json names. Publishes `plants` game data.
local species = require("plants/species")
local scatter = require("plants/scatter")
local site = require("plants/site")
local drape = require("@std/drape")

local function smooth(t)
	t = math.clamp(t, 0, 1)
	return t * t * (3 - 2 * t)
end

-- The plan distance from p to the nearest side of any ring.
local function to_edges(p, rings)
	local best = math.huge
	for _, ring in rings do
		local _, gap = drape.edge(ring, table.create(#ring, 0), p)
		best = math.min(best, gap)
	end
	return best
end

local function build(ctx, e, built, published)
	if e.hidden then
		return
	end
	local k = e.kind
	if (k.species == nil or #k.species == 0) and k.mix ~= nil and species.mix(k.mix) == nil then
		ctx.out.warn(`planting \`{e.id}\`: no plugin in use has the mix \`{k.mix}\`; planted as \`{species.DEFAULT}\``)
	end
	local list = species.resolve(k.species, k.mix)
	if #list == 0 then
		return
	end
	-- World plan points and heights of an outline (or a line).
	local function world(points)
		local plan, heights = {}, {}
		for i, p in points do
			local w = geo.transform({ p[1], p[2], p[3] }, e.transform)
			plan[i], heights[i] = { w[1], w[3] }, w[2]
		end
		return plan, heights
	end
	-- The main area or line, then any further parts.
	local parts = {}
	local given = { k }
	for _, part in k.parts or {} do
		given[#given + 1] = part
	end
	for _, part in given do
		if part.outline and #part.outline >= 3 then
			local ring, heights = world(part.outline)
			local holes = {}
			for _, hole in part.holes or {} do
				if #hole >= 3 then
					holes[#holes + 1] = (world(hole))
				end
			end
			parts[#parts + 1] = { ring = ring, heights = heights, holes = holes }
		elseif part.points and #part.points >= 2 then
			local line, heights = world(part.points)
			if part.closed and #line >= 3 then
				line[#line + 1] = line[1]
				heights[#heights + 1] = heights[1]
			end
			parts[#parts + 1] = { line = line, heights = heights }
		end
	end
	if #parts == 0 then
		return
	end
	local most = 0
	for _, sp in list do
		most = math.max(most, sp.spacing)
	end
	local keep_clear = k.keep_clear or 1
	local reach = keep_clear + most * 0.25 + 0.5
	local jitter = k.jitter or 0.3
	local bounds = { math.huge, math.huge, -math.huge, -math.huge }
	for _, part in parts do
		for _, p in part.ring or part.line do
			bounds = {
				math.min(bounds[1], p[1] - jitter),
				math.min(bounds[2], p[2] - jitter),
				math.max(bounds[3], p[1] + jitter),
				math.max(bounds[4], p[2] + jitter),
			}
		end
	end
	-- Left out, the groups keep_clear.json marks default; an empty list
	-- avoids nothing.
	local avoid = {}
	for _, name in k.avoid or site.defaults() do
		avoid[name] = true
	end
	local around = site.new(ctx, bounds, avoid, reach)
	local seed = if k.seed ~= nil then k.seed else geo.seed(e.id)
	local rand = scatter.rng(seed)
	local density, edge, clumps = k.density or 1, k.edge or 0, k.clumps or 0
	local clump_size = k.clump_size or 25
	local function keep(p, sp)
		return not around.blocked(p, keep_clear + sp.spacing * 0.25)
	end
	local limit = k.limit or 2000
	local count = 0
	for _, part in parts do
		if count >= limit then
			break
		end
		local ring = part.ring
		local rings = { ring }
		for _, hole in part.holes or {} do
			rings[#rings + 1] = hole
		end
		local function dense(p)
			local f = density
			if edge > 0 and ring then
				f *= smooth(to_edges(p, rings) / edge)
			end
			if clumps > 0 then
				local n = noise(p, { clump_size, clump_size }, seed % 65536)
				f *= 1 - clumps + clumps * smooth((n - 0.3) / 0.4)
			end
			return f
		end
		local plants
		if ring then
			plants = scatter.area({
				ring = ring,
				holes = part.holes,
				species = list,
				rand = rand,
				limit = limit - count,
				keep = keep,
				density = dense,
			})
		else
			plants = scatter.line({
				lines = { part.line },
				species = list,
				rand = rand,
				jitter = jitter,
				limit = limit - count,
				keep = keep,
				density = dense,
			})
		end
		-- Off every ground and terrain, the part's own height.
		local function own_height(p)
			if ring then
				return (drape.edge(ring, part.heights, p))
			end
			local line, heights = part.line, part.heights
			local best, h = math.huge, heights[1]
			for i = 1, #line - 1 do
				local a, b = line[i], line[i + 1]
				local dx, dz = b[1] - a[1], b[2] - a[2]
				local l2 = math.max(dx * dx + dz * dz, 1e-12)
				local t = math.clamp(((p[1] - a[1]) * dx + (p[2] - a[2]) * dz) / l2, 0, 1)
				local gap = math.sqrt((a[1] + dx * t - p[1]) ^ 2 + (a[2] + dz * t - p[2]) ^ 2)
				if gap < best then
					best = gap
					h = heights[i] + (heights[i + 1] - heights[i]) * t
				end
			end
			return h
		end
		for _, plant in plants do
			count += 1
			local sp = list[plant.i]
			local size = sp.size[1] + (sp.size[2] - sp.size[1]) * rand()
			local yaw = rand() * 2 * math.pi
			if sp.yaw == "along" and plant.d then
				yaw = math.atan2(plant.d[1], plant.d[2])
				-- A hedge section is long along its own X, like a fence panel.
				if sp.style == "hedge" then
					yaw -= math.pi / 2
				end
			end
			local p = plant.p
			local y = around.height(p) or own_height(p)
			-- A little sunk, so no plant hovers over a coarse ground.
			local base = { p[1], y - 0.05, p[2] }
			local stretch = nil
			if sp.style == "hedge" and plant.step and not sp.prefab and not sp.asset then
				stretch = plant.step / size
			end
			local id = `{e.id}#plant{count}`
			species.place(ctx, built, e, sp, id, base, yaw, size, stretch)
			published[#published + 1] = {
				at = base,
				heading = math.deg(yaw),
				scale = size,
				species = sp.name,
				style = sp.style,
				model = sp.prefab or sp.asset or species.piece_name(sp.style, sp.color),
				owner = e.id,
			}
		end
	end
end

return function(ctx)
	local built, published = {}, {}
	for _, e in ipairs(ctx.entities("planting")) do
		build(ctx, e, built, published)
	end
	if #published > 0 then
		ctx.out.data("plants", published)
	end
end
