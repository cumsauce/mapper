-- What stands on and under a road: street props, barriers and piers.
-- Vectors are 1-based arrays: V2 = {x, z},
-- V3 = {x, y, z}. `owner` is the entity table (only owner.group is read).
-- `profile` is the road profile table (JSON as the road entity stores it);
-- fields left out take the defaults (sidewalk 2.5, dressing true,
-- markings true, ruts 0). profile.props[kind] = {prefab?, asset?, spacing?, off?}.
--
--   local props = require("props")
--   props.KINDS                    -- the 19 prop kind names
--   props.spacing(profile, kind)   -- meters between a kind along a road, or nil
--                                  --   (barrier: length of one piece)
--
--   local p = props.Placer.new(ctx, drawing)
--     ctx      the generator ctx (sinks: ctx.out.entity / place / stand_in)
--     drawing  a draw.new() object the placeholders are drawn into; the caller
--              emits it (d:emit(owner.id, ...)). If nil the Placer makes its
--              own, readable as p.drawing.
--     p.used   set {[kind] = true} of kinds that fell back to a placeholder
--              (each is also reported once through ctx.out.stand_in)
--
--   p:model(owner, profile, kind, id, base, facing, tall) -> boolean
--       stand the profile's model for `kind` at base (V3), +Z toward facing (V2),
--       `tall` scaling height. false when the profile has none.
--   p:block(color, base, facing, size)      box on base; size {across, up, toward facing}
--   p:stand(owner, profile, kind, id, base, facing)   model or placeholder
--   p:light(owner, lumens, id, base, facing)          point light off a lamp
--   p:wires(a, b)                           two sagging wires between pole tops (V3, V3)
--   p:barrier(owner, profile, id, ends, facing)       ends = {a, b} (V3 each)
--   p:pier(owner, profile, id, under, floor, along, across)
--       under V3, floor number, along V2, across number
local vec = require("vec")
local font = require("font")

local add, sub, scale, unit, right = vec.add, vec.sub, vec.scale, vec.unit, vec.right

local M = {}

M.KINDS = {
	"exit_sign", "crash_cushion", "bollard", "ped_signal", "yield_sign", "utility_pole",
	"parked_car", "cone", "roadwork", "lamp", "tree", "bench", "bin", "hydrant",
	"speed_sign", "bus_stop", "barrier", "pier_column", "pier_cap",
}

function M.spacing(profile, kind)
	local set = profile.props and profile.props[kind]
	if set and set.off then
		return nil
	end
	if set and set.spacing then
		return set.spacing
	end
	local walk = profile.sidewalk
	if walk == nil then
		walk = 2.5
	end
	local dressing = profile.dressing
	if dressing == nil then
		dressing = true
	end
	local markings = profile.markings
	if markings == nil then
		markings = true
	end
	local ruts = profile.ruts or 0
	local usual = nil
	if kind == "barrier" then
		return 2
	elseif kind == "exit_sign" or kind == "crash_cushion" or kind == "ped_signal" or kind == "yield_sign" then
		return 1
	elseif kind == "pier_column" or kind == "pier_cap" then
		return 20
	elseif not dressing then
		usual = nil
	elseif kind == "lamp" and walk >= 1.5 then
		usual = 30
	elseif kind == "lamp" and walk == 0 and markings then
		usual = 45
	elseif kind == "speed_sign" and walk >= 1.5 then
		usual = 120
	elseif kind == "speed_sign" and walk == 0 and markings then
		usual = 200
	elseif kind == "hydrant" and walk >= 2 then
		usual = 90
	elseif kind == "bin" and walk >= 2 then
		usual = 45
	elseif kind == "tree" and walk >= 3.5 then
		usual = 14
	elseif kind == "bench" and walk >= 3.5 then
		usual = 60
	elseif kind == "bollard" and walk >= 3.5 then
		usual = 1.6
	elseif kind == "utility_pole" and walk == 0 and not markings and ruts > 0 then
		usual = 35
	end
	if usual ~= nil then
		return usual
	end
	-- Asking for a kind by name places it even where it is not usual.
	if set then
		if kind == "parked_car" then
			return 6
		elseif kind == "cone" then
			return 3
		elseif kind == "roadwork" then
			return 2.5
		elseif kind == "bollard" then
			return 1.6
		elseif kind == "utility_pole" then
			return 35
		end
		return 150
	end
	return nil
end

local Placer = {}
Placer.__index = Placer
M.Placer = Placer

function Placer.new(ctx, drawing)
	return setmetatable({
		ctx = ctx,
		drawing = drawing or draw.new(),
		used = {},
	}, Placer)
end

local function note(self, kind)
	if not self.used[kind] then
		self.used[kind] = true
		self.ctx.out.stand_in(kind)
		self.ctx.out.warn(
			"placeholder models: give each a model in road `profile.props.<kind>` (or ground `props`) as "
				.. '{"prefab": group} or {"asset": path}, or {"off": true}; signals and stop signs use '
				.. "`profile.signal_prefab` and `sign_prefab`"
		)
	end
end

function Placer:model(owner, profile, kind, id, base, facing, tall)
	local prop = profile.props and profile.props[kind]
	if not prop then
		return false
	end
	local transform = {
		translation = { base[1], base[2], base[3] },
		rotation = { 0, math.atan2(facing[1], facing[2]), 0 },
		scale = { 1, tall, 1 },
	}
	if prop.prefab then
		self.ctx.out.place({
			id = id,
			prefab = prop.prefab,
			transform = transform,
			hidden = false,
			group = owner.group,
		})
	elseif prop.asset then
		self.ctx.out.entity({
			id = id,
			name = id,
			kind = { type = "linked_prop", asset = prop.asset },
			transform = transform,
		})
	else
		return false
	end
	return true
end

function Placer:block(color, base, facing, size)
	local across = right(facing)
	local origin = { base[1], base[3] }
	local function corner(a, b)
		return add(origin, add(scale(across, a * size[1] / 2), scale(facing, b * size[3] / 2)))
	end
	local ring = { corner(-1, -1), corner(1, -1), corner(1, 1), corner(-1, 1) }
	for i = 1, 4 do
		local a, b = ring[i], ring[i % 4 + 1]
		local out = sub(scale(add(a, b), 0.5), origin)
		self.drawing:wall(color, a, b, base[2], base[2] + size[2], out)
	end
	self.drawing:floor(color, ring, base[2] + size[2])
end

local POLE = "#3a3e42"
local PARKED = { "#8f2f2a", "#2c4f7c", "#c9c9c4", "#2b2e31" }

function Placer:stand(owner, profile, kind, id, base, facing)
	if self:model(owner, profile, kind, id, base, facing, 1) then
		return
	end
	note(self, kind)
	local function up(h)
		return { base[1], base[2] + h, base[3] }
	end
	local function ahead(d, h)
		return { base[1] + facing[1] * d, base[2] + h, base[3] + facing[2] * d }
	end
	local function beside(side)
		local across = right(facing)
		return { base[1] + across[1] * side, base[2], base[3] + across[2] * side }
	end
	if kind == "lamp" then
		self:block(POLE, base, facing, { 0.16, 6, 0.16 })
		self:block(POLE, ahead(0.6, 5.9), facing, { 0.1, 0.1, 1.2 })
		self:block("#e8e2b8", ahead(1.2, 5.75), facing, { 0.3, 0.15, 0.5 })
	elseif kind == "tree" then
		self:block("#5b4632", base, facing, { 0.25, 2.4, 0.25 })
		self:block("#4d6b38", up(2.2), facing, { 2.2, 2, 2.2 })
	elseif kind == "bench" then
		self:block(POLE, base, facing, { 1.5, 0.42, 0.1 })
		self:block("#7a5a38", up(0.42), facing, { 1.8, 0.08, 0.5 })
		self:block("#7a5a38", ahead(-0.22, 0.55), facing, { 1.8, 0.4, 0.07 })
	elseif kind == "bin" then
		self:block("#2f4a3a", base, facing, { 0.5, 0.95, 0.5 })
	elseif kind == "hydrant" then
		self:block("#b3261e", base, facing, { 0.28, 0.6, 0.28 })
		self:block("#b3261e", up(0.6), facing, { 0.18, 0.18, 0.18 })
	elseif kind == "speed_sign" then
		self:block(POLE, base, facing, { 0.08, 2.1, 0.08 })
		self:block("#e8e8e2", up(2.1), facing, { 0.6, 0.75, 0.05 })
	elseif kind == "exit_sign" then
		for _, side in ipairs({ -1.2, 1.2 }) do
			self:block(POLE, beside(side), facing, { 0.12, 3.2, 0.12 })
		end
		self:block("#1f6b45", up(3), facing, { 3.4, 1.6, 0.08 })
		-- The word EXIT in pixel blocks, centred on the board.
		local columns, rows = font.runs("EXIT")
		local pixel = 0.14
		local left = -columns * pixel / 2
		local across = right(facing)
		for row, runs in ipairs(rows) do
			for _, run in ipairs(runs) do
				local start, length = run[1], run[2]
				local x = left + (start + length / 2) * pixel
				local at = {
					base[1] + across[1] * x + facing[1] * 0.05,
					base[2] + 3.0 + 1.25 - (row - 1) * pixel,
					base[3] + across[2] * x + facing[2] * 0.05,
				}
				self:block("#e8e8e2", at, facing, { length * pixel, pixel, 0.02 })
			end
		end
		self:block("#e8e8e2", ahead(0.05, 3.2), facing, { 2.6, 0.12, 0.02 })
	elseif kind == "crash_cushion" then
		for k = 0, 3 do
			self:block("#d8a51c", ahead(k * 0.55, 0), facing, { 0.9, 0.85, 0.45 })
		end
	elseif kind == "bollard" then
		self:block(POLE, base, facing, { 0.16, 0.9, 0.16 })
	elseif kind == "ped_signal" then
		self:block(POLE, base, facing, { 0.1, 2.5, 0.1 })
		self:block(POLE, up(2.5), facing, { 0.34, 0.4, 0.22 })
		self:block("#d0342c", ahead(0.12, 2.62), facing, { 0.2, 0.2, 0.02 })
	elseif kind == "yield_sign" then
		self:block(POLE, base, facing, { 0.08, 2, 0.08 })
		self:block("#b3261e", up(2), facing, { 0.75, 0.65, 0.04 })
		self:block("#e8e8e2", ahead(0.03, 2.2), facing, { 0.35, 0.3, 0.02 })
	elseif kind == "utility_pole" then
		self:block("#5b4632", base, facing, { 0.28, 8, 0.28 })
		self:block("#5b4632", up(7.4), facing, { 0.12, 0.12, 1.6 })
	elseif kind == "parked_car" then
		-- Facing is the way it points.
		local shade = PARKED[math.floor(math.abs(base[1] * 7.3 + base[3] * 3.1)) % 4 + 1]
		self:block(shade, up(0.3), facing, { 1.8, 0.6, 4.3 })
		self:block("#33434f", ahead(-0.2, 0.9), facing, { 1.7, 0.55, 2.2 })
		for _, e in ipairs({ -1.4, 1.4 }) do
			self:block("#151515", ahead(e, 0), facing, { 1.85, 0.62, 0.65 })
		end
	elseif kind == "cone" then
		self:block("#222222", base, facing, { 0.4, 0.04, 0.4 })
		self:block("#e0661c", up(0.04), facing, { 0.2, 0.35, 0.2 })
		self:block("#e8e8e2", up(0.39), facing, { 0.15, 0.12, 0.15 })
		self:block("#e0661c", up(0.51), facing, { 0.1, 0.2, 0.1 })
	elseif kind == "roadwork" then
		self:block("#e0661c", up(0.55), facing, { 2, 0.3, 0.12 })
		for _, side in ipairs({ -0.8, 0.8 }) do
			self:block(POLE, beside(side), facing, { 0.08, 0.55, 0.5 })
		end
	else
		-- bus_stop
		for _, side in ipairs({ -1.4, 1.4 }) do
			self:block(POLE, beside(side), facing, { 0.08, 2.4, 0.08 })
		end
		self:block("#33434f", up(2.4), facing, { 3.2, 0.12, 1.4 })
		self:block("#6d8796", ahead(-0.6, 0.3), facing, { 3, 1.9, 0.05 })
	end
end

function Placer:light(owner, lumens, id, base, facing)
	if lumens <= 0 then
		return
	end
	self.ctx.out.entity({
		id = id,
		name = id,
		kind = {
			type = "light",
			color = { 1, 0.82, 0.55 },
			intensity = lumens,
			range = 18,
		},
		group = owner.group,
		transform = {
			translation = { base[1] + facing[1] * 1.2, base[2] + 5.6, base[3] + facing[2] * 1.2 },
		},
	})
end

function Placer:wires(a, b)
	local across = scale(right(unit({ b[1] - a[1], b[3] - a[3] })), 0.7)
	for _, side in ipairs({ -1, 1 }) do
		local function at_t(t, half)
			local sag = 4 * t * (1 - t) * 0.6
			return {
				a[1] + (b[1] - a[1]) * t + across[1] * side,
				a[2] + (b[2] - a[2]) * t + 7.5 - sag + half,
				a[3] + (b[3] - a[3]) * t + across[2] * side,
			}
		end
		for k = 0, 7 do
			local t, u = k / 8, (k + 1) / 8
			for _, facing in ipairs({ 1, -1 }) do
				self.drawing:quad(
					"#1b1b1b",
					{ at_t(t, -0.015), at_t(u, -0.015), at_t(u, 0.015), at_t(t, 0.015) },
					{ across[1] * facing, 0, across[2] * facing }
				)
			end
		end
	end
end

local CONCRETE = "#a9a69d"

function Placer:barrier(owner, profile, id, ends, facing)
	local a, b = ends[1], ends[2]
	local middle = { (a[1] + b[1]) / 2, (a[2] + b[2]) / 2, (a[3] + b[3]) / 2 }
	if self:model(owner, profile, "barrier", id, middle, facing, 1) then
		return
	end
	note(self, "barrier")
	local side = scale(unit(facing), 0.12)
	local function at_end(p, w, h)
		return { p[1] + side[1] * w, p[2] + h, p[3] + side[2] * w }
	end
	for _, w in ipairs({ -1, 1 }) do
		self.drawing:quad(
			CONCRETE,
			{ at_end(a, w, 0), at_end(b, w, 0), at_end(b, w, 0.85), at_end(a, w, 0.85) },
			{ side[1] * w, 0, side[2] * w }
		)
	end
	self.drawing:quad(
		CONCRETE,
		{ at_end(a, -1, 0.85), at_end(b, -1, 0.85), at_end(b, 1, 0.85), at_end(a, 1, 0.85) },
		{ 0, 1, 0 }
	)
end

function Placer:pier(owner, profile, id, under, floor, along, across)
	local cap = under[2] - 0.8
	local foot = { under[1], floor - 0.2, under[3] }
	local tall = cap - foot[2]
	if tall <= 0.1 then
		return
	end
	if M.spacing(profile, "pier_column") ~= nil
		and not self:model(owner, profile, "pier_column", id .. "c", foot, along, tall)
	then
		note(self, "pier_column")
		self:block(CONCRETE, foot, along, { across * 0.45, tall, 1.1 })
	end
	local seat = { under[1], cap, under[3] }
	if M.spacing(profile, "pier_cap") ~= nil
		and not self:model(owner, profile, "pier_cap", id .. "h", seat, along, 1)
	then
		note(self, "pier_cap")
		self:block(CONCRETE, seat, along, { across, 0.8, 1.4 })
	end
end

return M
