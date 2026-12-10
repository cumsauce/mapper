-- The things a ground's `items` stand: built-in stand-ins drawn from boxes, or
-- the map's model when the ground's `props` names one for the kind. Point
-- items stand at `base` facing `facing`; line items (`railing`, `quay`) run
-- from `base` to `to`, with the water (the outside) to the right.
--
--   local models = require("lot/models")
--   models.KINDS                    every item kind
--   models.draw(ctx, d, owner, props, item, id, base, facing, to, height)
--       height(p) is the ground's height at a plan point
local vec = require("vec")
local place = require("lot/place")

local M = {}

M.KINDS = { "fountain", "monument", "bench", "lamp", "kiosk", "bollard", "planter", "tree", "railing", "quay" }

local STONE = "#b5ada0"
local DARK_STONE = "#8f877b"
local METAL = "#2f3336"
local WOOD = "#7a5a3c"
local LEAVES = "#4d6b38"
local POOL = "#3f6f80"
local GLOW = "glow:#ffdca0"
local QUAY = "#7d766c"

local function lift(base, h)
	return { base[1], base[2] + h, base[3] }
end

-- `base` moved `ahead` along `facing` and `across` to its right.
local function shift(base, facing, ahead, across, h)
	local r = vec.right(facing)
	return {
		base[1] + facing[1] * ahead + r[1] * across,
		base[2] + h,
		base[3] + facing[2] * ahead + r[2] * across,
	}
end

local function fountain(d, base, facing, size)
	local r = size or 3
	local sides = 12
	local ring = {}
	for k = 0, sides - 1 do
		local a = k / sides * 2 * math.pi
		ring[k + 1] = { base[1] + math.sin(a) * r, base[3] + math.cos(a) * r }
	end
	for k = 1, sides do
		local a, b = ring[k], ring[k % sides + 1]
		local mid = vec.scale(vec.add(a, b), 0.5)
		local out = vec.unit(vec.sub(mid, { base[1], base[3] }))
		place.block(d, STONE, vec.at(mid, base[2]), out, { vec.length(vec.sub(b, a)) + 0.12, 0.55, 0.4 })
	end
	local pool = {}
	for k = 0, sides - 1 do
		local a = k / sides * 2 * math.pi
		pool[k + 1] = { base[1] + math.sin(a) * (r - 0.2), base[3] + math.cos(a) * (r - 0.2) }
	end
	d:floor(POOL, pool, base[2] + 0.42)
	place.block(d, STONE, base, facing, { 0.9, 1.3, 0.9 })
	place.block(d, STONE, lift(base, 1.3), facing, { 2.2, 0.25, 2.2 })
	place.block(d, DARK_STONE, lift(base, 1.55), facing, { 0.35, 0.9, 0.35 })
end

local function monument(d, base, facing, size)
	local s = (size or 3) / 3
	place.block(d, DARK_STONE, base, facing, { 3.6 * s, 0.3, 3.6 * s })
	place.block(d, STONE, lift(base, 0.3), facing, { 2.6 * s, 1.2 * s, 2.6 * s })
	place.block(d, STONE, lift(base, 0.3 + 1.2 * s), facing, { 0.9 * s, 4.5 * s, 0.9 * s })
	place.block(d, "#5d4a32", lift(base, 0.3 + 5.7 * s), facing, { 0.7 * s, 1.6 * s, 0.5 * s })
end

local function bench(d, base, facing)
	place.block(d, WOOD, lift(base, 0.42), facing, { 1.8, 0.07, 0.45 })
	place.block(d, WOOD, shift(base, facing, -0.22, 0, 0.5), facing, { 1.8, 0.45, 0.06 })
	for _, x in { -0.8, 0.8 } do
		place.block(d, METAL, shift(base, facing, 0, x, 0), facing, { 0.07, 0.42, 0.42 })
	end
end

local function lamp(d, base, facing)
	place.block(d, METAL, base, facing, { 0.14, 4.2, 0.14 })
	place.block(d, METAL, shift(base, facing, 0.35, 0, 4.1), facing, { 0.1, 0.1, 0.8 })
	place.block(d, GLOW, shift(base, facing, 0.7, 0, 3.95), facing, { 0.35, 0.12, 0.35 })
end

local function kiosk(d, base, facing)
	local shades = { "#2f5a48", "#8a2f2a", "#2c4568", "#7a5a3c" }
	local shade = shades[math.floor(math.abs(base[1] * 3.7 + base[3] * 1.3)) % 4 + 1]
	place.block(d, shade, base, facing, { 2.4, 2.5, 2.4 })
	place.block(d, "#d9c9a0", shift(base, facing, 1.22, 0, 0.9), facing, { 1.6, 0.9, 0.04 })
	place.block(d, METAL, lift(base, 2.5), facing, { 3.2, 0.22, 3.2 })
end

local function railing(d, a, b, height)
	local ab = vec.sub(b, a)
	local side = vec.length(ab)
	if side < 0.1 then
		return
	end
	local out = vec.right(vec.unit(ab))
	local posts = math.max(1, math.ceil(side / 2))
	for m = 0, posts do
		local p = vec.add(a, vec.scale(ab, m / posts))
		place.block(d, METAL, vec.at(p, height(p)), out, { 0.06, 1.05, 0.06 })
	end
	for m = 0, posts - 1 do
		local mid = vec.add(a, vec.scale(ab, (m + 0.5) / posts))
		for _, up in { 0.5, 1.0 } do
			place.block(d, METAL, vec.at(mid, height(mid) + up), out, { side / posts, 0.05, 0.05 })
		end
	end
end

-- A quay wall: a stone face dropping `drop` meters from the ground's edge
-- toward the water on the right, with coping along the top.
local function quay(d, a, b, drop, height)
	local ab = vec.sub(b, a)
	local side = vec.length(ab)
	if side < 0.1 then
		return
	end
	local out = vec.right(vec.unit(ab))
	local pieces = math.max(1, math.ceil(side / 2))
	for m = 0, pieces - 1 do
		local p = vec.add(a, vec.scale(ab, m / pieces))
		local q = vec.add(a, vec.scale(ab, (m + 1) / pieces))
		local top = math.min(height(p), height(q))
		d:wall(QUAY, p, q, top - drop, top, out)
		local mid = vec.scale(vec.add(p, q), 0.5)
		place.block(d, STONE, vec.at(mid, top - 0.02), out, { side / pieces, 0.14, 0.6 })
	end
end

function M.draw(ctx, d, owner, props, item, id, base, facing, to, height)
	local kind = item.kind
	if kind == "railing" or kind == "quay" then
		if not to then
			return
		end
		local a = { base[1], base[3] }
		if kind == "railing" then
			railing(d, a, to, height)
		else
			quay(d, a, to, item.size or 3, height)
		end
		return
	end
	if kind == "tree" then
		place.stand(ctx, d, owner, props, "tree", id, base, facing)
		return
	end
	if place.model(ctx, owner, props, kind, id, base, facing, 1) then
		return
	end
	if kind == "fountain" then
		fountain(d, base, facing, item.size)
	elseif kind == "monument" then
		monument(d, base, facing, item.size)
	elseif kind == "bench" then
		bench(d, base, facing)
	elseif kind == "lamp" then
		lamp(d, base, facing)
	elseif kind == "kiosk" then
		kiosk(d, base, facing)
	elseif kind == "bollard" then
		place.block(d, METAL, base, facing, { 0.22, 0.9, 0.22 })
	elseif kind == "planter" then
		place.block(d, STONE, base, facing, { 1.4, 0.55, 1.4 })
		place.block(d, LEAVES, lift(base, 0.55), facing, { 1.1, 0.7, 1.1 })
	end
end

return M
