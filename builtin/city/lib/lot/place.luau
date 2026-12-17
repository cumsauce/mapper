-- What lots place: boxes, and the map's model or a placeholder for the two
-- kinds a ground uses (`tree`, `parked_car`). Places props on grounds.
local vec = require("@std/vec")
local props_lib = require("props")
local species = require("@nature/plants/species")

local M = {}

-- A box on `base`: `size` is across, up and toward `facing`.
function M.block(d, color, base, facing, size)
	local across = vec.right(facing)
	local b2 = { base[1], base[3] }
	local function corner(a, b)
		return vec.add(b2, vec.add(vec.scale(across, a * size[1] / 2), vec.scale(facing, b * size[3] / 2)))
	end
	local ring = { corner(-1, -1), corner(1, -1), corner(1, 1), corner(-1, 1) }
	for i = 1, 4 do
		local a, b = ring[i], ring[i % 4 + 1]
		local out = vec.sub(vec.scale(vec.add(a, b), 0.5), b2)
		d:wall(color, a, b, base[2], base[2] + size[2], out)
	end
	d:floor(color, ring, base[2] + size[2])
end

-- A rail from plan point `a` to `b`, its underside running from height `ya`
-- to `yb`, `high` tall and `thick` across. Its ends are open: posts close them.
function M.bar(d, color, a, b, ya, yb, high, thick)
	local out = vec.scale(vec.right(vec.unit(vec.sub(b, a))), thick / 2)
	local function at(p, y, side)
		return { p[1] + out[1] * side, y, p[2] + out[2] * side }
	end
	for _, side in { -1, 1 } do
		d:quad(
			color,
			{ at(a, ya, side), at(b, yb, side), at(b, yb + high, side), at(a, ya + high, side) },
			{ out[1] * side, 0, out[2] * side }
		)
	end
	d:quad(color, { at(a, ya + high, -1), at(b, yb + high, -1), at(b, yb + high, 1), at(a, ya + high, 1) }, { 0, 1, 0 })
	d:quad(color, { at(a, ya, -1), at(b, yb, -1), at(b, yb, 1), at(a, ya, 1) }, { 0, -1, 0 })
end

-- Stands the model for `kind` from `props`; false when there is none.
-- `rise` (meters a meter along `facing`) pitches it along a slope.
function M.model(ctx, owner, props, kind, id, base, facing, tall, rise)
	local prop = props[kind]
	if not prop then
		return false
	end
	local transform = {
		translation = base,
		rotation = props_lib.rotation(facing, rise),
		scale = { 1, tall, 1 },
	}
	if prop.prefab then
		ctx.out.place({ id = id, prefab = prop.prefab, transform = transform, group = owner.group })
	elseif prop.asset then
		ctx.out.entity({
			id = id,
			name = id,
			transform = transform,
			kind = { type = "linked_prop", asset = prop.asset, body = prop.body },
		})
	else
		return false
	end
	return true
end

local POLE = "#3a3e42"

-- Per drawing, the catalogue pieces built for it.
local BUILT = setmetatable({}, { __mode = "k" })

-- A street prop: the map's model, or the built-in one.
function M.stand(ctx, d, owner, props, kind, id, base, facing, rise)
	-- No two trees stand turned alike.
	if kind == "tree" then
		local a = math.rad(geo.seed(id) % 360)
		facing = { math.sin(a), math.cos(a) }
	end
	if M.model(ctx, owner, props, kind, id, base, facing, 1, rise) then
		return
	end
	local function up(h)
		return { base[1], base[2] + h, base[3] }
	end
	local function ahead(dist, h)
		return { base[1] + facing[1] * dist, base[2] + h, base[3] + facing[2] * dist }
	end
	if kind == "tree" and props.tree and props.tree.plant then
		-- A style from the plant catalogue, as a piece.
		local yaw = math.atan2(facing[1], facing[2])
		-- Pieces are built once per drawing: one ground's run.
		local built = BUILT[d] or {}
		BUILT[d] = built
		species.place(ctx, built, owner, species.resolve({ { style = props.tree.plant } })[1], id, base, yaw, 1)
	elseif kind == "tree" then
		M.block(d, "#5b4632", base, facing, { 0.25, 2.4, 0.25 })
		-- Its top clear of a lamp's (4.2 m), should one stand in it.
		M.block(d, "#4d6b38", up(2.2), facing, { 2.2, 2.1, 2.2 })
	elseif kind == "parked_car" then
		local shades = { "#8f2f2a", "#2c4f7c", "#c9c9c4", "#2b2e31" }
		local shade = shades[math.floor(math.abs(base[1] * 7.3 + base[3] * 3.1)) % 4 + 1]
		-- Level boxes, raised a little on a slope, with each axle on the
		-- ground under it.
		local tip = math.abs(rise or 0) * 1.4
		M.block(d, shade, up(0.3 + tip), facing, { 1.8, 0.6, 4.3 })
		M.block(d, "#33434f", ahead(-0.2, 0.9 + tip), facing, { 1.7, 0.55, 2.2 })
		for _, e in { -1.4, 1.4 } do
			local h = e * (rise or 0)
			M.block(d, "#151515", ahead(e, h), facing, { 1.85, 0.62 + tip - h, 0.65 })
		end
	end
end

return M
