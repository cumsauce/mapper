-- The things a ground's `items` stand: built-in stand-ins drawn from boxes, or
-- the map's model when the ground's `props` names one for the kind. Point
-- items stand at `base` facing `facing`; line items (`railing`, `quay`) run
-- from `base` to `to`, with the water (the outside) to the right.
--
--   local models = require("lot/models")
--   models.KINDS                    every item kind
--   models.draw(ctx, d, owner, props, item, id, base, facing, to, height, joint)
--       height(p) is the ground's height at a plan point; joint (line items):
--       {before, after}, the directions of the pieces of the same kind
--       meeting this one's ends (models.joints finds them)
--   models.joints(items, plan) -> {[index]: {before, after}}
--   models.coping(a, b, before, after, half) -> the 4 corners of a quay's coping
local vec = require("@std/vec")
local place = require("lot/place")
local art = require("@std/art")

local M = {}

M.KINDS = {
	"fountain", "monument", "bench", "lamp", "kiosk", "bollard", "planter", "tree",
	"shed", "mailbox", "picnic_table", "dumpster", "bin_store", "bike_rack", "clothesline",
	"railing", "quay",
}

-- Item kinds drawn from the generic art (lib/art).
local ART = {
	shed = "garden_shed",
	mailbox = "mailbox",
	picnic_table = "picnic_table",
	dumpster = "dumpster",
	bin_store = "bin_store",
	bike_rack = "bike_rack",
	clothesline = "clothesline",
}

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
	-- The rim: 0.4 m of stone round the ring, mitred at each corner so its
	-- top is one surface, never overlapping blocks.
	local function round(by)
		local out = {}
		for k = 0, sides - 1 do
			local t = k / sides * 2 * math.pi
			out[k + 1] = { base[1] + math.sin(t) * by, base[3] + math.cos(t) * by }
		end
		return out
	end
	local outer, inner = round(r + 0.2), round(r - 0.2)
	local high = base[2] + 0.55
	for k = 1, sides do
		local j = k % sides + 1
		local mid = vec.scale(vec.add(outer[k], outer[j]), 0.5)
		local away = vec.unit(vec.sub(mid, { base[1], base[3] }))
		d:wall(STONE, outer[k], outer[j], base[2], high, away)
		d:wall(STONE, inner[k], inner[j], base[2], high, vec.scale(away, -1))
		d:quad(STONE, {
			vec.at(outer[k], high),
			vec.at(outer[j], high),
			vec.at(inner[j], high),
			vec.at(inner[k], high),
		}, { 0, 1, 0 })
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
	-- The arm a little under the pole's top, so their tops never coincide.
	place.block(d, METAL, shift(base, facing, 0.35, 0, 4.05), facing, { 0.1, 0.1, 0.8 })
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
		local p, q = vec.add(a, vec.scale(ab, m / posts)), vec.add(a, vec.scale(ab, (m + 1) / posts))
		for _, up in { 0.5, 1.0 } do
			place.bar(d, METAL, p, q, height(p) + up, height(q) + up, 0.05, 0.05)
		end
	end
end

-- The way to push a joint's point out to the right so both sides it joins
-- stay `1` from their lines: d1 runs into the joint, d2 out of it.
local function mitre(d1, d2)
	local n = vec.unit(vec.add(vec.right(d1), vec.right(d2)))
	local c = math.max(vec.dot(n, vec.right(d2)), 0.5)
	return vec.scale(n, 1 / c)
end

-- The coping on a quay piece from `a` to `b`, `half` meters each side of
-- the line, mitred against the piece before (running `before`) and after
-- (running `after`): {a left, b left, b right, a right}. Neighbours
-- computed this way share their corners exactly.
function M.coping(a, b, before, after, half)
	local d = vec.unit(vec.sub(b, a))
	local ma, mb = mitre(before or d, d), mitre(d, after or d)
	return {
		vec.sub(a, vec.scale(ma, half)),
		vec.sub(b, vec.scale(mb, half)),
		vec.add(b, vec.scale(mb, half)),
		vec.add(a, vec.scale(ma, half)),
	}
end

-- A quay wall: a stone face dropping `drop` meters from the ground's edge
-- toward the water on the right, with coping along the top. Pieces of one
-- quay meeting at a bend share the face's edge and the coping's corners.
local function quay(d, a, b, drop, height, before, after)
	local ab = vec.sub(b, a)
	local side = vec.length(ab)
	if side < 0.1 then
		return
	end
	local dir = vec.unit(ab)
	local out = vec.right(dir)
	local toward = { out[1], 0, out[2] }
	local pieces = math.max(1, math.ceil(side / 2))
	for m = 0, pieces - 1 do
		local p = vec.add(a, vec.scale(ab, m / pieces))
		local q = vec.add(a, vec.scale(ab, (m + 1) / pieces))
		local hp, hq = height(p), height(q)
		d:quad(QUAY, { vec.at(p, hp - drop), vec.at(q, hq - drop), vec.at(q, hq), vec.at(p, hp) }, toward)
	end
	local c = M.coping(a, b, before, after, 0.3)
	local function low(p)
		return vec.at(p, height(p) - 0.02)
	end
	local function high(p)
		return vec.at(p, height(p) + 0.12)
	end
	d:quad(STONE, { high(c[1]), high(c[2]), high(c[3]), high(c[4]) }, { 0, 1, 0 })
	d:quad(STONE, { low(c[4]), low(c[3]), high(c[3]), high(c[4]) }, toward)
	d:quad(STONE, { low(c[2]), low(c[1]), high(c[1]), high(c[2]) }, { -out[1], 0, -out[2] })
end

-- How far out from its middle a large item's level pad reaches: it stands
-- on a stone pad a step over the highest ground under it, walled down to
-- the lowest, so on a slope it neither floats nor sinks.
local PAD = {
	fountain = function(item)
		return (item.size or 3) + 0.6
	end,
	monument = function(item)
		return 1.8 * (item.size or 3) / 3 + 0.4
	end,
	kiosk = function()
		return 1.9
	end,
}
-- How far out a small item reaches: it stands on the lowest ground under
-- it, so no end floats.
local SPREAD = { bench = 0.9, planter = 0.7, lamp = 0.1, bollard = 0.1 }
-- The pad's step over the highest ground.
local STEP = 0.15
M.STEP = STEP

-- The lowest and highest ground under a square `r` out from `base`.
local function under(base, facing, r, height)
	local right = vec.right(facing)
	local lo, hi = math.huge, -math.huge
	for _, a in { -1, 0, 1 } do
		for _, b in { -1, 0, 1 } do
			local p = {
				base[1] + facing[1] * a * r + right[1] * b * r,
				base[3] + facing[2] * a * r + right[2] * b * r,
			}
			local h = height(p)
			lo, hi = math.min(lo, h), math.max(hi, h)
		end
	end
	return lo, hi
end

function M.draw(ctx, d, owner, props, item, id, base, facing, to, height, joint)
	local kind = item.kind
	if PAD[kind] and height then
		local r = PAD[kind](item)
		local lo, hi = under(base, facing, r, height)
		if hi - lo > 0.05 then
			local top = hi + STEP
			place.block(d, DARK_STONE, { base[1], lo - 0.1, base[3] }, facing, { 2 * r, top - lo + 0.1, 2 * r })
			base = { base[1], top, base[3] }
		end
	elseif SPREAD[kind] and height then
		base = { base[1], (under(base, facing, SPREAD[kind], height)), base[3] }
	end
	if kind == "railing" or kind == "quay" then
		if not to then
			return
		end
		local a = { base[1], base[3] }
		if kind == "railing" then
			railing(d, a, to, height)
		else
			joint = joint or {}
			quay(d, a, to, item.size or 3, height, joint.before, joint.after)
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
	if ART[kind] then
		art.place(ctx, nil, ART[kind], id, base, facing, owner.group)
	elseif kind == "fountain" then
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

-- For each line item, the directions of the items of the same kind whose
-- far end is its start (before) and whose start is its far end (after).
function M.joints(items, plan)
	local ends = {}
	for i, item in items do
		if (item.kind == "quay" or item.kind == "railing") and item.to then
			ends[i] = { plan(item.at), plan(item.to) }
		end
	end
	local function near(p, q)
		return vec.length(vec.sub(p, q)) < 0.01
	end
	local out = {}
	for i, e in ends do
		local joint = {}
		for j, f in ends do
			if i ~= j and items[i].kind == items[j].kind then
				if near(f[2], e[1]) then
					joint.before = vec.unit(vec.sub(f[2], f[1]))
				end
				if near(f[1], e[2]) then
					joint.after = vec.unit(vec.sub(f[2], f[1]))
				end
			end
		end
		out[i] = joint
	end
	return out
end

return M
