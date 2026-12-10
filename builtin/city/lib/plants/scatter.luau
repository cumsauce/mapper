-- Seeded placement for plantings: blue-noise points in an area and slots
-- along lines. Pure: the caller says what is clear and how dense it is.
--
--   local scatter = require("plants/scatter")
--   scatter.rng(seed) -> rand       rand() in [0, 1), the same run for a seed
--   scatter.pick(species, r) -> i   a species by weight, r in [0, 1)
--   scatter.area(spec) -> {{p = Vec2, i = species index, r = radius}}
--       spec: ring, holes?, species (each with weight, spacing), rand, limit,
--             keep(p, sp) -> boolean (clear of obstacles),
--             density(p) -> 0..1 (nil: everywhere 1)
--       Dart throwing with a grid: two plants stand at least the sum of
--       their radii apart, a radius being half the species' spacing over the
--       square root of the density there (so thinner ground spaces them
--       out); below a density of 1/16 nothing is planted.
--   scatter.line(spec) -> {{p, i, d = unit direction, step}}
--       spec: lines ({{Vec2}} polylines), species, rand, jitter (meters),
--             limit, keep, density
--       One slot per species' spacing along each line, a species picked by
--       weight per slot, nudged up to `jitter` along and across; density
--       leaves a slot empty by chance.
local M = {}

-- Least density planted; it sets the widest radius (4 times the usual).
local THINNEST = 1 / 16

function M.rng(seed)
	local s = math.floor(math.abs(seed or 0)) % 4294967296
	s = bit32.bxor(s, 0x9e3779b9)
	if s == 0 then
		s = 0x2545f491
	end
	return function()
		s = bit32.bxor(s, bit32.lshift(s, 13))
		s = bit32.bxor(s, bit32.rshift(s, 17))
		s = bit32.bxor(s, bit32.lshift(s, 5))
		return s / 4294967296
	end
end

function M.pick(species, r)
	local total = 0
	for _, sp in species do
		total += sp.weight
	end
	if total <= 0 then
		return math.clamp(math.floor(r * #species) + 1, 1, #species)
	end
	local at = r * total
	for i, sp in species do
		at -= sp.weight
		if at < 0 then
			return i
		end
	end
	return #species
end

local function inside(p, ring, holes)
	if not geo.inside(p, ring) then
		return false
	end
	for _, hole in holes or {} do
		if geo.inside(p, hole) then
			return false
		end
	end
	return true
end

local function key(ix, iz)
	return (ix + 1048576) * 2097152 + (iz + 1048576)
end

function M.area(spec)
	local ring, holes, list, rand = spec.ring, spec.holes or {}, spec.species, spec.rand
	local limit = spec.limit or 2000
	local out = {}
	if #list == 0 or #ring < 3 then
		return out
	end
	local lo, hi = { math.huge, math.huge }, { -math.huge, -math.huge }
	for _, p in ring do
		lo = { math.min(lo[1], p[1]), math.min(lo[2], p[2]) }
		hi = { math.max(hi[1], p[1]), math.max(hi[2], p[2]) }
	end
	local area = math.abs(geo.area(ring))
	for _, hole in holes do
		area -= math.abs(geo.area(hole))
	end
	if area <= 0 then
		return out
	end
	local least, most, total, mean = math.huge, 0, 0, 0
	for _, sp in list do
		least = math.min(least, sp.spacing)
		most = math.max(most, sp.spacing)
		total += sp.weight
		mean += sp.weight * sp.spacing
	end
	mean = if total > 0 then mean / total else (least + most) / 2
	local tries = math.clamp(math.ceil(area / (mean * mean) * 10), 200, 60000)
	tries = math.min(tries, limit * 40)
	local cell = math.max(least, most / 3)
	local grid = {}
	local widest = 0
	for _ = 1, tries do
		if #out >= limit then
			break
		end
		local i = M.pick(list, rand())
		local p = { lo[1] + rand() * (hi[1] - lo[1]), lo[2] + rand() * (hi[2] - lo[2]) }
		if not inside(p, ring, holes) then
			continue
		end
		local dense = if spec.density then spec.density(p) else 1
		if dense < THINNEST then
			continue
		end
		local r = list[i].spacing / 2 / math.sqrt(math.min(dense, 1))
		local ix, iz = math.floor(p[1] / cell), math.floor(p[2] / cell)
		local reach = math.ceil((r + widest) / cell)
		local free = true
		for a = ix - reach, ix + reach do
			for b = iz - reach, iz + reach do
				for _, q in grid[key(a, b)] or {} do
					local dx, dz = q.p[1] - p[1], q.p[2] - p[2]
					local apart = r + q.r
					if dx * dx + dz * dz < apart * apart then
						free = false
						break
					end
				end
				if not free then
					break
				end
			end
			if not free then
				break
			end
		end
		if free and spec.keep(p, list[i]) then
			local plant = { p = p, i = i, r = r }
			out[#out + 1] = plant
			local k = key(ix, iz)
			grid[k] = grid[k] or {}
			table.insert(grid[k], plant)
			widest = math.max(widest, r)
		end
	end
	return out
end

function M.line(spec)
	local list, rand, jitter = spec.species, spec.rand, spec.jitter or 0
	local limit = spec.limit or 2000
	local out = {}
	if #list == 0 then
		return out
	end
	for _, points in spec.lines do
		local s0 = 0
		for k = 1, #points - 1 do
			local a, b = points[k], points[k + 1]
			local dx, dz = b[1] - a[1], b[2] - a[2]
			local long = math.sqrt(dx * dx + dz * dz)
			if long < 1e-6 then
				continue
			end
			local d = { dx / long, dz / long }
			local across = { -d[2], d[1] }
			-- The first slot of a line stands half a spacing in; the rest
			-- carry on from the last segment's spacing.
			local s = s0
			while s <= long and #out < limit do
				local i = M.pick(list, rand())
				local sp = list[i]
				if s == 0 and k == 1 then
					s = sp.spacing / 2
					if s > long then
						break
					end
				end
				local along = (rand() - 0.5) * 2 * jitter
				local side = (rand() - 0.5) * 2 * jitter
				local t = math.clamp(s + along, 0, long)
				local p = { a[1] + d[1] * t + across[1] * side, a[2] + d[2] * t + across[2] * side }
				local dense = if spec.density then spec.density(p) else 1
				local chance = rand()
				if chance < dense and spec.keep(p, sp) then
					out[#out + 1] = { p = p, i = i, d = d, step = sp.spacing }
				end
				s += sp.spacing
			end
			s0 = s - long
		end
	end
	return out
end

return M
