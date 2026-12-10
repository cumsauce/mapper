--[[
Painted marks, ironwork and sweeps along a road, and the shader surface
(`Sheet`) they are painted into. Includes the bits
of src/procedural.rs the road needs; same names and argument order.

Types:

  Mark  = {kind, rect = {4}, ["repeat"] = {4}, color = {r, g, b, a}, height,
           roughness, metallic, slot, slant, wears}
          (mapper_terrain::surface::Mark; `repeat` is a Luau keyword, so
          write m["repeat"]). kind: marks.RECT, marks.ELLIPSE, marks.TRIANGLE.
  Sheet = {materials = {string}, recipe = Recipe}
  Recipe = {width, tracks = {Track}, age, grain, wear, upright, seed,
            feather = {a, b}, marks = {Mark}}; leave out what is default.
  Track = {at, half, grime, polish, sink, rut, scuff, mottle} (road/wear.luau).
  Road  = see road/cross.luau (needs road.entity.id, road.profile, road.axis,
          road.setback = {head, tail}).

Functions:

  marks.paint(color, x: {x0, x1}, s: {s0, s1}) -> Mark     -- paint::paint
  marks.rgb(hex) -> {r, g, b} | nil                        -- paint::rgb
  marks.sheet(base) -> Sheet                               -- Sheet::new
  marks.accepts(material) -> bool                          -- Sheet::accepts
  marks.slot(sheet, material) -> number | nil (zero-based) -- Sheet::slot
  marks.material(sheet) -> string                          -- Sheet::material
  marks.ironwork(profile, lanes: {number}, {from, to}) -> {Mark}
  marks.layers(profile, length, sheet) -> {Mark}   (may add to sheet.materials)
  marks.sweeps(road, d)                            -- box sections along the road

Constants: marks.MARKS = 128 (most marks a surface holds), marks.SLOTS = 4.
]]
local axis = require("road/axis")

local M = {}

local point = axis.point

M.RECT = 0
M.ELLIPSE = 1
M.TRIANGLE = 2
M.MARKS = 128
M.SLOTS = 4

local function clamp(v, lo, hi)
	if v < lo then
		return lo
	elseif v > hi then
		return hi
	end
	return v
end

function M.rgb(hex)
	if type(hex) ~= "string" or string.sub(hex, 1, 1) ~= "#" then
		return nil
	end
	local digits = string.sub(hex, 2, 7)
	if not string.match(digits, "^%x%x%x%x%x%x$") then
		return nil
	end
	local v = tonumber(digits, 16)
	local r, g, b = bit32.extract(v, 16, 8), bit32.extract(v, 8, 8), bit32.extract(v, 0, 8)
	return { r / 255, g / 255, b / 255 }
end

function M.paint(color, x, s)
	local c = M.rgb(color) or { 0.9, 0.9, 0.9 }
	return {
		kind = M.RECT,
		rect = { x[1], x[2], s[1], s[2] },
		["repeat"] = { 0, 0, 0, 0 },
		color = { c[1], c[2], c[3], 1 },
		height = 0.004,
		roughness = 0.6,
		metallic = 0,
		slot = -1,
		slant = 0,
		wears = true,
	}
end

function M.accepts(material)
	return string.sub(material, 1, 1) == "#" or string.sub(material, 1, 4) == "mat:"
end

function M.sheet(base)
	return { materials = { base }, recipe = {} }
end

function M.slot(sheet, material)
	if not M.accepts(material) then
		return nil
	end
	for i, m in sheet.materials do
		if m == material then
			return i - 1
		end
	end
	if #sheet.materials < M.SLOTS then
		table.insert(sheet.materials, material)
		return #sheet.materials - 1
	end
	return nil
end

function M.material(sheet)
	-- Empty lists would reach the host as maps, so they are left out.
	local recipe = {}
	for k, v in sheet.recipe do
		if not (type(v) == "table" and next(v) == nil) then
			recipe[k] = v
		end
	end
	return paint.material({ materials = sheet.materials, recipe = recipe })
end

-- Manhole covers down the lanes and drain grates in the gutters.
function M.ironwork(profile, lanes, range)
	local from, to = range[1], range[2]
	local function metal(color, x, s, height)
		local mark = M.paint(color, x, s)
		mark.metallic = 0.7
		mark.roughness = 0.45
		mark.height = height
		mark.wears = false
		return mark
	end
	local out = {}
	local s = from + 9
	local n = 0
	while s < (to - 4) and #lanes > 0 do
		local x = lanes[n % #lanes + 1] + (if n % 2 == 0 then 0.3 else -0.2)
		for _, c in { { "#4a4c4e", 0.42, 0.006 }, { "#303234", 0.34, -0.004 } } do
			local r = c[2]
			local cover = metal(c[1], { x - r, x + r }, { s - r, s + r }, c[3])
			cover.kind = M.ELLIPSE
			table.insert(out, cover)
		end
		s = s + 34
		n += 1
	end
	local half = M.width(profile) / 2
	s = from + 3
	while s < (to - 2) do
		for _, x in { { -half + 0.04, -half + 0.4 }, { half - 0.4, half - 0.04 } } do
			table.insert(out, metal("#55585a", x, { s, s + 0.7 }, 0.004))
			local slots =
				metal("#111213", { x[1] + 0.04, x[2] - 0.04 }, { s + 0.05, s + 0.65 }, -0.02)
			slots["repeat"] = { 0.1, 0.05, 0, 0 }
			table.insert(out, slots)
		end
		s = s + 28
	end
	return out
end

-- Curb to curb.
function M.width(profile)
	local lanes = (profile.lanes_forward + profile.lanes_back) * profile.lane_width
	local bus = profile.bus_lane
	bus = if type(bus) == "number" and bus > 0 then bus else 0
	return (profile.median + lanes) + 2 * (profile.parking + profile.bike + bus)
end

local SHAPES = { rect = M.RECT, ellipse = M.ELLIPSE, triangle = M.TRIANGLE }

-- A profile's own layers, in surface meters.
function M.layers(profile, length, sheet)
	local half = M.width(profile) / 2
	local out = {}
	for _, layer in profile.layers or {} do
		local from = layer.from or "center"
		local function across(x)
			if from == "left" then
				return x - half
			elseif from == "right" then
				return half - x
			end
			return x
		end
		local function along(s)
			if s < 0 then
				return length + s
			end
			return s
		end
		local x = if layer.across then { across(layer.across[1]), across(layer.across[2]) } else { -half, half }
		local s = if layer.along then { along(layer.along[1]), along(layer.along[2]) } else { 0, 1e5 }
		local color = if layer.color then M.rgb(layer.color) else nil
		local rgb = color or { 0, 0, 0 }
		local ea = layer.every_along or { 0, 0 }
		local ex = layer.every_across or { 0, 0 }
		local shape = layer.shape or "rect"
		local slot = -1
		if layer.material then
			slot = M.slot(sheet, layer.material) or -1
		end
		local mark = {
			kind = SHAPES[shape] or M.RECT,
			rect = { math.min(x[1], x[2]), math.max(x[1], x[2]), math.min(s[1], s[2]), math.max(s[1], s[2]) },
			["repeat"] = { ea[1], ea[2], ex[1], ex[2] },
			color = { rgb[1], rgb[2], rgb[3], if color then clamp(layer.opacity or 1, 0, 1) else 0 },
			height = layer.height or 0,
			roughness = layer.roughness or -1,
			metallic = layer.metallic or 0,
			slot = slot,
			slant = layer.slant or 0,
			wears = layer.wears ~= false,
		}
		local p = layer.points
		if shape == "triangle" and p then
			mark.rect = { across(p[1][1]), along(p[1][2]), across(p[2][1]), along(p[2][2]) }
			mark["repeat"] = { across(p[3][1]), along(p[3][2]), 0, 0 }
		end
		table.insert(out, mark)
	end
	return out
end

-- The profile's box sections along the road.
function M.sweeps(road, d)
	local ax = road.axis
	local from, to = road.setback[1], ax.length - road.setback[2]
	for _, sweep in road.profile.sweeps or {} do
		local whole = to - from
		local every = sweep.every or { whole, whole }
		local period, on = every[1], every[2]
		local start = from
		local count = 0
		while start < (to - 0.01) and count < 5000 do
			local stations = axis.span(ax, start, math.min(start + on, to))
			local x = { sweep.across - (sweep.width / 2), sweep.across + (sweep.width / 2) }
			local function corner(st, c)
				return point(st, x[c[1] + 1], c[2])
			end
			local low, high = sweep.bottom, sweep.height
			local material = sweep.material
			for k = 1, #stations - 1 do
				local w0, w1 = stations[k], stations[k + 1]
				local side = { -w0.d[2], w0.d[1] }
				local faces = {
					{ { 0, high }, { 1, high }, { 0, 1, 0 } },
					{ { 0, low }, { 1, low }, { 0, -1, 0 } },
					{ { 0, low }, { 0, high }, { -side[1], 0, -side[2] } },
					{ { 1, low }, { 1, high }, { side[1], 0, side[2] } },
				}
				for _, f in faces do
					local a, b = f[1], f[2]
					d:quad(material, { corner(w0, a), corner(w0, b), corner(w1, b), corner(w1, a) }, f[3])
				end
			end
			for _, e in { { stations[1], -1 }, { stations[#stations], 1 } } do
				local st, way = e[1], e[2]
				d:quad(material, {
					corner(st, { 0, low }),
					corner(st, { 1, low }),
					corner(st, { 1, high }),
					corner(st, { 0, high }),
				}, { st.d[1] * way, 0, st.d[2] * way })
			end
			start = start + math.max(period, 0.2)
			count += 1
		end
	end
end

return M
