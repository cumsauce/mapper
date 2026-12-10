-- What a building publishes for games: its `buildings` entry, the `walks`
-- segments people walk inside and out of it and its garage `parking` bays
-- (formats in docs/cities.md, "Game data"). A collector gathers one
-- building's parts; `publish` hands every collector's lists to ctx.out.data
-- once, leaving empty ones out.
local M = {}

local function r3(x)
	return math.floor(x * 1000 + 0.5) / 1000
end

-- A world point rounded to the millimeter.
function M.point(p)
	return { r3(p[1]), r3(p[2]), r3(p[3]) }
end

-- Degrees from +Z toward +X of a plan direction {x, z}, 0 to 360.
function M.heading(d)
	local deg = math.deg(math.atan2(d[1], d[2]))
	if deg < 0 then
		deg += 360
	end
	return r3(deg)
end

function M.new(owner)
	return { owner = owner, walks = {}, parking = {}, buildings = {} }
end

-- A walk segment from `a` to `b` (world [x, y, z]); `level` the storey or
-- deck index, nil outside.
function M.walk(col, a, b, width, kind, level)
	if math.abs(a[1] - b[1]) + math.abs(a[2] - b[2]) + math.abs(a[3] - b[3]) < 1e-4 then
		return
	end
	col.walks[#col.walks + 1] = {
		a = M.point(a),
		b = M.point(b),
		width = r3(width),
		kind = kind,
		owner = col.owner,
		level = level,
	}
end

-- A chain of walk segments through `points`.
function M.chain(col, points, width, kind, level)
	for i = 1, #points - 1 do
		M.walk(col, points[i], points[i + 1], width, kind, level)
	end
end

-- A parking bay: centre `at` on its deck, the way a parked car faces
-- (plan direction), width and length, deck index and the aisle point a car
-- drives from.
function M.bay(col, at, facing, size, level, access)
	col.parking[#col.parking + 1] = {
		at = M.point(at),
		heading = M.heading(facing),
		size = { r3(size[1]), r3(size[2]) },
		kind = "garage",
		owner = col.owner,
		level = level,
		access = access and M.point(access) or nil,
	}
end

-- A door of the building's entry: where its middle meets the ground at the
-- wall, the plan direction it faces out, its kind and clear width.
function M.door(entry, at, outward, kind, width)
	entry.doors = entry.doors or {}
	entry.doors[#entry.doors + 1] = {
		at = M.point(at),
		facing = M.heading(outward),
		kind = kind,
		width = r3(width),
	}
end

-- The start of a `buildings` entry.
function M.entry(e, ring, base, height, floors)
	local footprint = {}
	for i, p in ipairs(ring) do
		footprint[i] = { r3(p[1]), r3(p[2]) }
	end
	local out = {
		id = e.id,
		footprint = footprint,
		base = r3(base),
		height = r3(height),
		floors = floors,
	}
	local address = e.kind.address
	if type(address) == "table" and address.street ~= nil and address.number ~= nil then
		out.address = { street = address.street, number = address.number }
	end
	return out
end

-- A use for the whole building from its rooms' uses, or nil.
function M.use_of(rooms)
	local shop, home, office = false, false, false
	for _, r in ipairs(rooms) do
		if r.use == "shop" then
			shop = true
		elseif r.use == "office" then
			office = true
		elseif r.use ~= "storage" and r.use ~= "room" then
			home = true
		end
	end
	if shop and (home or office) then
		return "mixed"
	elseif shop then
		return "shop"
	elseif office and not home then
		return "office"
	elseif home then
		return "residential"
	end
	return nil
end

-- Every collector's lists, joined, as ctx.out.data; empty ones left out.
function M.publish(ctx, cols)
	local all = { buildings = {}, walks = {}, parking = {} }
	for _, col in ipairs(cols) do
		for name, list in pairs(all) do
			for _, x in ipairs(col[name]) do
				list[#list + 1] = x
			end
		end
	end
	for _, name in ipairs({ "buildings", "walks", "parking" }) do
		if #all[name] > 0 then
			ctx.out.data(name, all[name])
		end
	end
end

return M
