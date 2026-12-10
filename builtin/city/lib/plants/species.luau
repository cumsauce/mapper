-- The plant catalogue: placeholder styles (low-poly stand-ins, each drawn
-- once as a piece), named mixes of species, and placing one plant as the
-- built-in piece, a prefab group or a linked asset. Used by the `planting`
-- generator, and by street and ground trees that name a `plant` style.
--
--   local species = require("plants/species")
--   species.STYLES[style]            {height, spacing, color, yaw}: a style's defaults
--   species.MIXES[mix]               a list of species, as a planting's `species`
--   species.resolve(list, mix)       species with every field filled in:
--                                    {style, weight, spacing, size = {lo, hi}, color,
--                                     prefab, asset, yaw, height, name}
--   species.draw(d, style, color)    the placeholder at the origin, +Z ahead (generators)
--   species.piece(ctx, built, style, color) -> name
--                                    the piece `city/plant/<style>/<color>`, built
--                                    once per `built` table (generators)
--   species.place(ctx, built, owner, sp, id, base, yaw, scale, stretch)
--                                    one plant at base (V3): the species' prefab,
--                                    asset or placeholder piece (built once per
--                                    `built`, a table the run keeps), turned
--                                    `yaw` radians from +Z toward +X; `stretch`
--                                    scales a placeholder along +Z (a hedge's run)
local M = {}

M.STYLES = {
	round = { height = 7, spacing = 8, color = "#4d6b38", yaw = "random" },
	conifer = { height = 9, spacing = 6, color = "#2f4f35", yaw = "random" },
	palm = { height = 8, spacing = 7, color = "#5f8a3a", yaw = "random" },
	bush = { height = 1.2, spacing = 2.2, color = "#56743c", yaw = "random" },
	hedge = { height = 1.3, spacing = 1, color = "#3f5f2e", yaw = "along" },
	grass = { height = 0.5, spacing = 0.8, color = "#7d9448", yaw = "random" },
}

M.ORDER = { "round", "conifer", "palm", "bush", "hedge", "grass" }

M.MIXES = {
	park = {
		{ style = "round", weight = 3, spacing = 10 },
		{ style = "conifer", weight = 1, spacing = 8 },
		{ style = "bush", weight = 3, spacing = 3 },
	},
	woods = {
		{ style = "round", weight = 2, spacing = 6 },
		{ style = "conifer", weight = 3, spacing = 5 },
		{ style = "bush", weight = 2, spacing = 2.5 },
	},
	yard = {
		{ style = "round", weight = 1, spacing = 7, size = { 0.6, 0.9 } },
		{ style = "bush", weight = 3, spacing = 2.5 },
	},
	garden = {
		{ style = "round", weight = 1, spacing = 8, size = { 0.6, 0.9 } },
		{ style = "bush", weight = 3, spacing = 2.5 },
		{ style = "grass", weight = 2, spacing = 1.2 },
	},
	hedge = { { style = "hedge", size = { 1, 1 } } },
	avenue = { { style = "round", spacing = 12, size = { 0.95, 1.05 } } },
	meadow = { { style = "grass", weight = 6 }, { style = "bush", weight = 1, spacing = 3 } },
	palms = { { style = "palm", weight = 3, spacing = 8 }, { style = "bush", weight = 2, spacing = 2.5 } },
}

function M.resolve(list, mix)
	local from = list
	if from == nil or #from == 0 then
		from = M.MIXES[mix or "park"] or M.MIXES.park
	end
	local out = {}
	for i, s in from do
		local style = M.STYLES[s.style or "round"] and (s.style or "round") or "round"
		local base = M.STYLES[style]
		local size = s.size or { 0.8, 1.2 }
		local lo, hi = size[1] or 1, size[2] or size[1] or 1
		out[i] = {
			style = style,
			name = s.name or style,
			weight = math.max(s.weight or 1, 0),
			spacing = math.max(s.spacing or base.spacing, 0.2),
			size = { math.min(lo, hi), math.max(lo, hi) },
			color = s.color or base.color,
			prefab = s.prefab,
			asset = s.asset,
			yaw = s.yaw or base.yaw,
			height = base.height,
		}
	end
	return out
end

local TRUNK, PALM_TRUNK = "#5b4632", "#7a6447"

-- A fan of triangles over a ring of V3 points, facing `toward`.
local function cap(d, color, ring, toward)
	for k = 2, #ring - 1 do
		d:triangle(color, { ring[1], ring[k], ring[k + 1] }, toward)
	end
end

-- The ring of `n` points of radius `r` at height `y` round plan point `c`.
local function circle(c, y, r, n, turn)
	local out = {}
	for k = 0, n - 1 do
		local a = turn + 2 * math.pi * k / n
		out[k + 1] = { c[1] + r * math.sin(a), y, c[2] + r * math.cos(a) }
	end
	return out
end

-- The sides of a frustum from (c0, y0, r0) to (c1, y1, r1), `n` sided; r1 = 0
-- is a cone. `bottom` and `top` close its ends.
local function frustum(d, color, c0, y0, r0, c1, y1, r1, n, bottom, top)
	local turn = math.pi / n
	local low, high = circle(c0, y0, r0, n, turn), circle(c1, y1, r1, n, turn)
	for k = 1, n do
		local j = k % n + 1
		local a = turn + 2 * math.pi * (k - 0.5) / n
		-- Outward, tipped up as the side leans in.
		local lean = (r0 - r1) / math.max(y1 - y0, 1e-3)
		local out = { math.sin(a), lean, math.cos(a) }
		if r1 <= 1e-4 then
			d:triangle(color, { low[k], low[j], high[1] }, out)
		else
			d:quad(color, { low[k], low[j], high[j], high[k] }, out)
		end
	end
	if bottom then
		cap(d, color, low, { 0, -1, 0 })
	end
	if top and r1 > 1e-4 then
		cap(d, color, high, { 0, 1, 0 })
	end
end

local O = { 0, 0 }

function M.draw(d, style, color)
	if style == "round" then
		frustum(d, TRUNK, O, 0, 0.2, O, 3, 0.14, 5, false, false)
		frustum(d, color, O, 2.6, 1.6, O, 4.4, 2.6, 7, true, false)
		frustum(d, color, O, 4.4, 2.6, O, 6.2, 1.8, 7, false, false)
		frustum(d, color, O, 6.2, 1.8, O, 7, 0, 7, false, false)
	elseif style == "conifer" then
		frustum(d, TRUNK, O, 0, 0.22, O, 1.8, 0.16, 5, false, false)
		frustum(d, color, O, 1.2, 2.4, O, 5, 0, 6, true, false)
		frustum(d, color, O, 3.4, 1.8, O, 7.2, 0, 6, true, false)
		frustum(d, color, O, 5.6, 1.2, O, 9, 0, 6, true, false)
	elseif style == "palm" then
		local crown = { 0.35, 7.6 }
		frustum(d, PALM_TRUNK, O, 0, 0.22, { 0.1, 0 }, 4, 0.17, 5, false, false)
		frustum(d, PALM_TRUNK, { 0.1, 0 }, 4, 0.17, { crown[1], 0 }, crown[2], 0.13, 5, false, true)
		for k = 0, 6 do
			local a = 2 * math.pi * k / 7
			local dir, side = { math.sin(a), math.cos(a) }, { math.cos(a), -math.sin(a) }
			local function at(out, up, across)
				return {
					crown[1] + dir[1] * out + side[1] * across,
					crown[2] + up,
					dir[2] * out + side[2] * across,
				}
			end
			local leaf = { at(0, 0, 0), at(1.6, 0.35, 0.3), at(3.2, -1, 0), at(1.6, 0.35, -0.3) }
			d:quad(color, leaf, { 0, 1, 0 })
			d:quad(color, { leaf[4], leaf[3], leaf[2], leaf[1] }, { 0, -1, 0 })
		end
	elseif style == "bush" then
		frustum(d, color, O, 0, 0.6, O, 0.55, 0.9, 6, false, false)
		frustum(d, color, O, 0.55, 0.9, O, 1.2, 0, 6, false, false)
	elseif style == "hedge" then
		local x, z, h = 0.4, 0.5, 1.3
		for _, side in { { { -x, -z }, { x, -z }, { 0, -1 } }, { { x, -z }, { x, z }, { 1, 0 } }, { { x, z }, { -x, z }, { 0, 1 } }, { { -x, z }, { -x, -z }, { -1, 0 } } } do
			d:wall(color, side[1], side[2], 0, h, side[3])
		end
		d:floor(color, { { -x, -z }, { x, -z }, { x, z }, { -x, z } }, h)
	else
		-- grass: blades leaning out, seen from both sides.
		for k = 0, 4 do
			local a = 2 * math.pi * k / 5 + 0.4
			local dir, side = { math.sin(a), math.cos(a) }, { math.cos(a), -math.sin(a) }
			local r, tip = 0.08, 0.22 + 0.05 * (k % 2)
			local blade = {
				{ dir[1] * r + side[1] * 0.05, 0, dir[2] * r + side[2] * 0.05 },
				{ dir[1] * r - side[1] * 0.05, 0, dir[2] * r - side[2] * 0.05 },
				{ dir[1] * tip, 0.5 - 0.08 * (k % 3), dir[2] * tip },
			}
			d:triangle(color, blade, { dir[1], 0.3, dir[2] })
			d:triangle(color, blade, { -dir[1], -0.3, -dir[2] })
		end
	end
end

function M.piece(ctx, built, style, color)
	color = color or M.STYLES[style].color
	local name = `city/plant/{style}/{color}`
	if not built[name] then
		built[name] = true
		local d = draw.new()
		M.draw(d, style, color)
		d:piece(name)
	end
	return name
end

function M.place(ctx, built, owner, sp, id, base, yaw, scale, stretch)
	local transform = {
		translation = { base[1], base[2], base[3] },
		rotation = { 0, yaw, 0 },
		scale = { scale, scale, scale },
	}
	if sp.prefab then
		ctx.out.place({ id = id, prefab = sp.prefab, transform = transform, group = owner.group })
	elseif sp.asset then
		ctx.out.entity({
			id = id,
			name = id,
			transform = transform,
			kind = { type = "linked_prop", asset = sp.asset },
		})
	else
		-- A built-in piece's own height is its style's; the scale is the size.
		transform.scale[3] = scale * (stretch or 1)
		local piece = M.piece(ctx, built, sp.style, sp.color)
		ctx.out.place({ id = id, piece = piece, transform = transform, group = owner.group })
	end
end

return M
