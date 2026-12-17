-- What stands on and under a road: street props, barriers and piers.
-- Vectors are 1-based arrays: V2 = {x, z},
-- V3 = {x, y, z}. `owner` is the entity table (only owner.group is read).
-- `profile` is the road profile table (JSON as the road entity stores it);
-- fields left out take the defaults (sidewalk 2.5, dressing true,
-- markings true, ruts 0). profile.props[kind] = {prefab?, asset?, spacing?, off?, plant?};
-- `plant` (tree only) names a style of the plant catalogue (@nature/plants/species).
--
--   local props = require("props")
--   props.KINDS                    -- the 25 prop kind names
--   props.spacing(profile, kind)   -- meters between a kind along a road, or nil
--                                  --   (barrier: length of one piece)
--
--   local p = props.Placer.new(ctx, drawing)
--     ctx      the generator ctx (sinks: ctx.out.entity / place)
--     drawing  a draw.new() object the built-in models are drawn into; the caller
--              emits it (d:emit(owner.id, ...)). If nil the Placer makes its
--              own, readable as p.drawing.
--
--   p:model(owner, profile, kind, id, base, facing, tall) -> boolean
--       stand the profile's model for `kind` at base (V3), +Z toward facing (V2),
--       `tall` scaling height. false when the profile has none.
--   p:block(color, base, facing, size)      box on base; size {across, up, toward facing}
--   p:stand(owner, profile, kind, id, base, facing, text?)
--       the profile's model, else the built-in one; an exit_sign reads `text`.
--       A built-in one is the piece `city/<kind>` (an exit sign's per text, a
--       parked car's per colour), built once at the origin and placed with
--       `id`: export stores it once and draws each placement as a copy.
--   p:lettering(color, text, base, facing, height)    stroke letters on a face
--   p:light(owner, lumens, id, base, facing)          point light off a lamp
--   p:wires(a, b)                           two sagging wires between pole tops (V3, V3)
--   p:barrier(owner, profile, id, ends, facing)       ends = {a, b} (V3 each)
--   p:pier(owner, profile, id, under, floor, along, across)
--       under V3, floor number, along V2, across number
local vec = require("@std/vec")
local font = require("@std/font")
local species = require("@nature/plants/species")
local art = require("@std/art")

local add, sub, scale, unit, right = vec.add, vec.sub, vec.scale, vec.unit, vec.right

local function vec3add(a, b)
	return { a[1] + b[1], a[2] + b[2], a[3] + b[3] }
end

local function vec3sub(a, b)
	return { a[1] - b[1], a[2] - b[2], a[3] - b[3] }
end

local M = {}

M.KINDS = {
	"exit_sign", "crash_cushion", "bollard", "ped_signal", "yield_sign", "utility_pole",
	"parked_car", "cone", "roadwork", "lamp", "tree", "tree_planter", "bench", "bin", "hydrant",
	"speed_sign", "bus_stop", "barrier", "pier_column", "pier_cap",
	"tram_pole", "crossbuck", "rail_barrier", "street_sign", "tunnel_portal",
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
	elseif kind == "crossbuck" or kind == "rail_barrier" then
		return 1
	elseif kind == "street_sign" and dressing and walk >= 1.5 then
		return 1
	elseif kind == "tram_pole" then
		return 30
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
	elseif kind == "tree_planter" then
		return 1
	-- Street trees are for the wide sidewalks of a downtown boulevard.
	elseif kind == "tree" and walk >= 4.5 then
		usual = 18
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

-- The rotation (XYZ Euler, as a transform's) of a model facing plan
-- direction `facing` whose front rises `rise` meters a meter: turned, then
-- pitched about its own sideways axis, so it sits along a slope.
function M.rotation(facing, rise)
	local yaw = math.atan2(facing[1], facing[2])
	if not rise or math.abs(rise) < 1e-4 then
		return { 0, yaw, 0 }
	end
	-- Pitching about +X tips the front (+Z) down.
	local pitch = -math.atan(rise)
	local sy, cy, sp, cp = math.sin(yaw), math.cos(yaw), math.sin(pitch), math.cos(pitch)
	return { math.atan2(sp, cy * cp), math.asin(math.clamp(sy * cp, -1, 1)), math.atan2(-sy * sp, cy) }
end

-- What a car knocks over unless the slot says otherwise.
local LOOSE = { cone = "dynamic", roadwork = "dynamic", bin = "dynamic" }

local Placer = {}
Placer.__index = Placer
M.Placer = Placer

function Placer.new(ctx, drawing)
	return setmetatable({
		ctx = ctx,
		drawing = drawing or draw.new(),
	}, Placer)
end

-- Does nothing it is asked, drawing included: for a road another shard
-- draws, dressed only for what it leaves on the network (room taken, stops).
local function nothing() end
local NOTHING = setmetatable({}, {
	__index = function()
		return nothing
	end,
})
-- With `stops`, it dresses only bus stops (for net.bus_stops).
function Placer.dry(ctx, stops)
	return setmetatable({ ctx = ctx, drawing = NOTHING, dry = true, stops = stops }, {
		__index = function()
			return nothing
		end,
	})
end

-- `roll`, if given, tips its +X side up that many radians: a piece that runs
-- across its facing, like a guardrail, following a slope.
function Placer:model(owner, profile, kind, id, base, facing, tall, rise, roll)
	local prop = profile.props and profile.props[kind]
	if not prop then
		return false
	end
	local transform = {
		translation = { base[1], base[2], base[3] },
		rotation = if roll then { 0, math.atan2(facing[1], facing[2]), roll } else M.rotation(facing, rise),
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
			kind = { type = "linked_prop", asset = prop.asset, body = prop.body or LOOSE[kind] },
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

-- `text` in strokes `0.13 * height` wide, its capitals `height` high, centered
-- across `facing` on `base` (V3, the baseline) and facing it.
function Placer:lettering(color, text, base, facing, height)
	local wide, strokes = font.strokes(text)
	-- The reader looks along -facing, so their right is left of `facing`.
	local across = scale(right(facing), -1)
	local pen = height * 0.13
	local toward = { facing[1], 0, facing[2] }
	local function at(x, y)
		local u = (x - wide / 2) * height
		return { base[1] + across[1] * u, base[2] + y * height, base[3] + across[2] * u }
	end
	for _, line in strokes do
		for i = 1, #line - 1 do
			local a, b = at(line[i][1], line[i][2]), at(line[i + 1][1], line[i + 1][2])
			local d = { b[1] - a[1], b[2] - a[2], b[3] - a[3] }
			local l = math.sqrt(d[1] * d[1] + d[2] * d[2] + d[3] * d[3])
			if l > 1e-5 then
				-- Each piece runs on half a pen past its ends to close the joins.
				local s = pen / 2 / l
				local e = { d[1] * s, d[2] * s, d[3] * s }
				-- Sideways within the face: the face normal crossed with the stroke.
				local n = {
					toward[2] * e[3] - toward[3] * e[2],
					toward[3] * e[1] - toward[1] * e[3],
					toward[1] * e[2] - toward[2] * e[1],
				}
				local p, q = vec3sub(a, e), vec3add(b, e)
				self.drawing:quad(color, { vec3sub(p, n), vec3sub(q, n), vec3add(q, n), vec3add(p, n) }, toward)
			end
		end
	end
end

-- A rectangular outline `pen` wide, `wide` by `high`, its bottom edge
-- centered on `base`, facing `facing`.
function Placer:frame(color, base, facing, wide, high, inset, pen)
	local across = right(facing)
	local toward = { facing[1], 0, facing[2] }
	local function at(x, y)
		return { base[1] + across[1] * x, base[2] + y, base[3] + across[2] * x }
	end
	local x0, x1 = -wide / 2, wide / 2
	local y0, y1 = inset, inset + high
	for _, r in { { x0, y0, x1, y0 + pen }, { x0, y1 - pen, x1, y1 }, { x0, y0, x0 + pen, y1 }, { x1 - pen, y0, x1, y1 } } do
		self.drawing:quad(color, { at(r[1], r[2]), at(r[3], r[2]), at(r[3], r[4]), at(r[1], r[4]) }, toward)
	end
end

local POLE = "#3a3e42"
local SIGN_GREEN = "#1f6b45"
local SIGN_WHITE = "#e8e8e2"
local PARKED = { "#8f2f2a", "#2c4f7c", "#c9c9c4", "#2b2e31" }

-- `rise`, if given, pitches it along a slope (see M.rotation).
function Placer:stand(owner, profile, kind, id, base, facing, text, rise)
	if kind == "tree" then
		-- One on a sidewalk grows out of a planter, square to the street.
		local walk = profile.sidewalk
		if (walk == nil or walk > 0) and M.spacing(profile, "tree_planter") then
			self.built = self.built or {}
			local own = profile.props and profile.props.tree_planter
			art.place(self.ctx, self.built, "tree_planter", (string.gsub(id, "#tree", "#tree_planter", 1)), { base[1], base[2] - 0.12, base[3] }, facing, owner.group, own)
		end
		-- No two trees stand turned alike.
		local a = math.rad(geo.seed(id) % 360)
		facing = { math.sin(a), math.cos(a) }
	end
	if self:model(owner, profile, kind, id, base, facing, 1, rise) then
		return
	end
	-- A tree may take a style from the plant catalogue.
	local own = profile.props and profile.props[kind]
	if kind == "tree" and own and own.plant then
		self.built = self.built or {}
		local name = species.piece(self.ctx, self.built, own.plant)
		self.ctx.out.place({
			id = id,
			piece = name,
			transform = {
				translation = { base[1], base[2], base[3] },
				rotation = { 0, math.atan2(facing[1], facing[2]), 0 },
			},
			group = owner.group,
		})
		return
	end
	-- A street name sign is the generic art's.
	if kind == "street_sign" then
		self.built = self.built or {}
		art.place(self.ctx, self.built, "street_name_sign", id, base, facing, owner.group)
		return
	end
	local name, shade = `city/{kind}`, nil
	if kind == "exit_sign" then
		name = `{name}/{text or "EXIT"}`
	elseif kind == "speed_sign" and text then
		name = `{name}/{text}`
	elseif kind == "parked_car" then
		shade = PARKED[math.floor(math.abs(base[1] * 7.3 + base[3] * 3.1)) % 4 + 1]
		name = `{name}/{shade}`
	end
	-- Each run builds the pieces it places, once: a cached run is whole.
	self.built = self.built or {}
	if not self.built[name] then
		self.built[name] = true
		local drawing = self.drawing
		self.drawing = draw.new()
		self:shape(kind, { 0, 0, 0 }, { 0, 1 }, text, shade)
		self.drawing:piece(name)
		self.drawing = drawing
	end
	self.ctx.out.place({
		id = id,
		piece = name,
		transform = {
			translation = { base[1], base[2], base[3] },
			rotation = M.rotation(facing, rise),
		},
		group = owner.group,
	})
end

-- The built-in model of `kind` on `base`, facing `facing`.
function Placer:shape(kind, base, facing, text, shade)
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
		-- The arm a little under the pole's top, so their tops never coincide.
		self:block(POLE, ahead(0.6, 5.85), facing, { 0.1, 0.1, 1.2 })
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
		-- The limit, in km/h, when the road has one.
		if text then
			self:lettering("#1a1a1a", text, ahead(0.05, 2.1 + 0.22), facing, 0.3)
		end
	elseif kind == "exit_sign" then
		-- A green board with the destination over EXIT, sized to the words.
		local destination = font.fit(font.upper(text or "EXIT"), 20)
		local big, small = 0.42, 0.26
		local wide = math.max(font.strokes(destination) * big, font.strokes("EXIT") * small) + 0.8
		wide = math.max(wide, 2.4)
		local high = 0.3 + big + 0.24 + small + 0.3
		local bottom = 3
		for _, side in ipairs({ -1, 1 }) do
			self:block(POLE, beside(side * (wide / 2 - 0.5)), facing, { 0.12, bottom + 0.2, 0.12 })
		end
		self:block(SIGN_GREEN, up(bottom), facing, { wide, high, 0.08 })
		local face = 0.05
		self:frame(SIGN_WHITE, ahead(face, bottom), facing, wide - 0.16, high - 0.16, 0.08, 0.05)
		self:lettering(SIGN_WHITE, destination, ahead(face, bottom + high - 0.3 - big), facing, big)
		self:lettering(SIGN_WHITE, "EXIT", ahead(face, bottom + 0.3), facing, small)
	elseif kind == "tram_pole" then
		self:block(POLE, base, facing, { 0.24, 7, 0.24 })
		self:block(POLE, up(6.25), facing, { 0.12, 0.12, 0.5 })
	elseif kind == "crossbuck" then
		self:block(POLE, base, facing, { 0.09, 2.9, 0.09 })
		-- Two white boards crossed at right angles, red-edged, both faces.
		local across = right(facing)
		local c = { base[1] + facing[1] * 0.06, base[2] + 2.45, base[3] + facing[2] * 0.06 }
		for _, lean in ipairs({ 1, -1 }) do
			local u = { across[1] * 0.42 * lean, 0.42, across[2] * 0.42 * lean }
			local v = { -across[1] * 0.085 * lean, 0.085, -across[2] * 0.085 * lean }
			for _, pair in ipairs({ { "#b3261e", 1.25, 0 }, { "#e8e8e2", 1, 0.004 } }) do
				local k, out = pair[2], pair[3]
				local o = { c[1] + facing[1] * out, c[2], c[3] + facing[2] * out }
				local function p(a, b)
					return { o[1] + u[1] * a * k + v[1] * b * k, o[2] + u[2] * a * k + v[2] * b * k, o[3] + u[3] * a * k + v[3] * b * k }
				end
				local ring = { p(-1, -1), p(1, -1), p(1, 1), p(-1, 1) }
				self.drawing:quad(pair[1], ring, { facing[1], 0, facing[2] })
				if out == 0 then
					self.drawing:quad(pair[1], { ring[4], ring[3], ring[2], ring[1] }, { -facing[1], 0, -facing[2] })
				end
			end
		end
	elseif kind == "rail_barrier" then
		-- A post with its boom raised, striped red and white.
		self:block("#d9d6cf", base, facing, { 0.35, 1.1, 0.35 })
		local beside_up = function(h)
			local across = right(facing)
			return { base[1] - across[1] * 0.25, base[2] + h, base[3] - across[2] * 0.25 }
		end
		for k = 0, 7 do
			local color = if k % 2 == 0 then "#c62f26" else "#eeeeea"
			self:block(color, beside_up(0.7 + k * 0.5), facing, { 0.1, 0.5, 0.1 })
		end
		self:block("#d0342c", up(1.1), facing, { 0.22, 0.22, 0.12 })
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
	-- A model runs along its own X: tipped so its ends meet the run's.
	local f = unit(facing)
	local run = (b[1] - a[1]) * f[2] - (b[3] - a[3]) * f[1]
	local roll = if math.abs(run) > 1e-4 then math.atan((b[2] - a[2]) / run) else 0
	if self:model(owner, profile, "barrier", id, middle, facing, 1, nil, roll) then
		return
	end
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
		self:block(CONCRETE, foot, along, { across * 0.45, tall, 1.1 })
	end
	local seat = { under[1], cap, under[3] }
	if M.spacing(profile, "pier_cap") ~= nil
		and not self:model(owner, profile, "pier_cap", id .. "h", seat, along, 1)
	then
		self:block(CONCRETE, seat, along, { across, 0.8, 1.4 })
	end
end

return M
