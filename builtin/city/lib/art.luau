-- Generic stand-in models: rooftop plant, facade fittings and yard things,
-- made in Modeler (`art/city/*.glb` in the Mapper repository) and turned into
-- Luau data by `scripts/art-to-luau.py` (`lib/art/<name>.luau`). Each is
-- drawn once per run as the piece `art/<name>` and placed as copies, which
-- export stores once. A game swaps one by passing its own prefab or glTF:
-- `own = {prefab}` or `{asset}` places that instead.
--
--   local art = require("art")
--   art.NAMES                              every model
--   art.size(name) -> {x, y, z}             its extent, meters
--   art.place(ctx, built, name, id, base, facing, group, own?, scale?)
--       stand `name` at base ([x, y, z]) with its +Z toward facing ([x, z]);
--       `built` is a table the caller keeps for the run (pieces drawn so far);
--       nil keeps one for `ctx`
local M = {}

M.NAMES = {
	"water_tank", "stair_hut", "ac_unit", "vent_stack", "satellite_dish",
	"window_ac", "balcony", "wall_lamp", "shop_sign",
	"dumpster", "garden_shed", "mailbox", "picnic_table", "street_name_sign",
	"fire_escape", "chimney", "bike_rack", "bin_store", "clothesline", "garage_door",
}

local loaded = {}
-- Pieces drawn in each run, by its ctx.
local runs = setmetatable({}, { __mode = "k" })

local function model(name)
	local m = loaded[name]
	if m == nil then
		m = require(`art/{name}`)
		loaded[name] = m
	end
	return m
end

function M.size(name)
	local m = model(name)
	return { m.max[1] - m.min[1], m.max[2] - m.min[2], m.max[3] - m.min[3] }
end

-- Draws the model into a new drawing and makes it the piece `art/<name>`.
local function build(name)
	local m = model(name)
	local d = draw.new()
	for _, part in m.parts do
		local p = part.points
		for i = 1, #p - 8, 9 do
			local a = { p[i], p[i + 1], p[i + 2] }
			local b = { p[i + 3], p[i + 4], p[i + 5] }
			local c = { p[i + 6], p[i + 7], p[i + 8] }
			local u = { b[1] - a[1], b[2] - a[2], b[3] - a[3] }
			local v = { c[1] - a[1], c[2] - a[2], c[3] - a[3] }
			local n = { u[2] * v[3] - u[3] * v[2], u[3] * v[1] - u[1] * v[3], u[1] * v[2] - u[2] * v[1] }
			d:triangle(part.color, { a, b, c }, n)
		end
	end
	d:piece(`art/{name}`)
end

function M.place(ctx, built, name, id, base, facing, group, own, scale)
	local transform = {
		translation = { base[1], base[2], base[3] },
		rotation = { 0, math.atan2(facing[1], facing[2]), 0 },
		scale = { scale or 1, scale or 1, scale or 1 },
	}
	if own and own.prefab then
		ctx.out.place({ id = id, prefab = own.prefab, transform = transform, group = group })
		return
	end
	if own and own.asset then
		ctx.out.entity({ id = id, name = id, kind = { type = "linked_prop", asset = own.asset }, transform = transform, group = group })
		return
	end
	if built == nil then
		built = runs[ctx] or {}
		runs[ctx] = built
	end
	if not built[name] then
		built[name] = true
		build(name)
	end
	ctx.out.place({ id = id, piece = `art/{name}`, transform = transform, group = group })
end

return M
