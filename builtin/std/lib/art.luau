-- Generic stand-in models: rooftop plant, facade fittings and yard things.
-- Each is a few boxes (`art_models`, drawn with `box`): placeholders that read
-- as what they are, no more. Each is drawn once per run as the piece
-- `art/<name>` and placed as copies, which export stores once. A game swaps
-- one by passing its own prefab or glTF: `own = {prefab}` or `{asset}` places
-- that instead.
--
--   local art = require("art")
--   art.NAMES                              every model
--   art.size(name) -> {x, y, z}             its extent, meters
--   art.place(ctx, built, name, id, base, facing, group, own?, scale?)
--       stand `name` at base ([x, y, z]) with its +Z toward facing ([x, z]);
--       `built` is a table the caller keeps for the run (pieces drawn so far);
--       nil keeps one for `ctx`
--   art.stand_in(ctx, built, name, id, base, facing, group)
--       the same, reported as a placeholder model in use
local M = {}

M.NAMES = {
	"water_tank", "stair_hut", "ac_unit", "vent_stack", "satellite_dish",
	"window_ac", "balcony", "wall_lamp", "shop_sign",
	"dumpster", "garden_shed", "mailbox", "picnic_table", "street_name_sign",
	"fire_escape", "tree_planter", "chimney", "bike_rack", "bin_store", "clothesline", "garage_door",
}

local models = require("art_models")
local box = require("box")
-- Pieces drawn in each run, by its ctx.
local runs = setmetatable({}, { __mode = "k" })

function M.size(name)
	local lo, hi = { math.huge, math.huge, math.huge }, { -math.huge, -math.huge, -math.huge }
	for _, b in models[name] do
		for i = 1, 3 do
			lo[i] = math.min(lo[i], b[2][i])
			hi[i] = math.max(hi[i], b[3][i])
		end
	end
	return { hi[1] - lo[1], hi[2] - lo[2], hi[3] - lo[3] }
end

-- Draws the model's boxes into a new drawing and makes it the piece `art/<name>`.
local function build(name)
	local d = draw.new()
	for _, b in models[name] do
		box.add(d, b[1], b[2], b[3])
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

-- `place` with nothing in its slot: the map's warnings list `name` among the
-- placeholder models in use.
function M.stand_in(ctx, built, name, id, base, facing, group)
	ctx.out.stand_in(name)
	M.place(ctx, built, name, id, base, facing, group)
end

return M
