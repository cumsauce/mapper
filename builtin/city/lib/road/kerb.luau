--[[
Kerbs, paved strips, faces and weathered fringes.

Types (V2 = {x, z}, V3 = {x, y, z}; Station as in road/axis.luau):

  Rail    = {s, foot: V3, top: V3, back: V3}
            a kerb's line at one place: the foot of its face, the corner
            above it, and the back of the stone.
  Edge    = {s, p: V3, out: V2, low}
            the edge of a flat surface (number, V3, V2, number): how
            far along, the point, which way is out, how low its side reaches.
  Profile = the road's `profile` table as in the entity JSON
            (`e.kind.profile`): curb_height, weather, curb, paving, ...
  d       = a mesh builder from draw.new().

Functions:

  kerb.levels(d) -> near, far
      from now on kerb stones drawn "into" d go into `near` and a plain
      kerb strip into `far`, for the caller to emit at those levels of detail.
  kerb.kerb(d, material, rails: {Rail}, weather, seed)
      kerb stones along the rails, chipped and shifted by age.
  kerb.plain(d, material, rails: {Rail})
      a plain kerb along the rails: its face and top, two quads a rail.
  kerb.paved(d, profile, seed, stations: {Station}, {edge, far}, side, outer: bool,
             dips: {{a, b}})
      paving behind a kerb from offset `edge` to `far`, `side` the way from
      the kerb into the paving; an outer one ends unevenly. Dips lower the
      kerb to meet crossings between stations a and b.
  kerb.strip(d, material, stations, {near, far}, lift)
  kerb.face(d, material, stations, offset, {bottom, top}, side)
      side 1 faces right, -1 left; a negative bottom reaches the level base.
  kerb.fringe(d, {top, side}, line: {Edge}, weather, seed)
      an edge's side face, left ragged by age.

Constants: kerb.KERB = 0.15 (stone width), kerb.STONE = 1.2 (stone
length), kerb.DEPTH = 0.4 (deck thickness seen from the side
`DEPTH` of road/mod.rs).
]]
local axis = require("road/axis")

local M = {}

local point = axis.point

local KERB = 0.15
local STONE = 1.2
local DEPTH = 0.4
M.KERB = KERB
M.STONE = STONE
M.DEPTH = DEPTH

local function mix(a, b, t)
	return { a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, a[3] + (b[3] - a[3]) * t }
end

local function mix32(a, b, t)
	return {
		(a[1] + ((b[1] - a[1]) * t)),
		(a[2] + ((b[2] - a[2]) * t)),
		(a[3] + ((b[3] - a[3]) * t)),
	}
end

local function clamp(v, lo, hi)
	if v < lo then
		return lo
	elseif v > hi then
		return hi
	end
	return v
end

-- Draws whose kerb stones go elsewhere: d -> {near, far}.
local levels = setmetatable({}, { __mode = "k" })

function M.levels(d)
	local near, far = draw.new(), draw.new()
	levels[d] = { near = near, far = far }
	return near, far
end

function M.plain(d, material, rails)
	local count = #rails
	if count < 2 then
		return
	end
	local r = rails[1]
	local toward = { r.top[1] - r.back[1], 0, r.top[3] - r.back[3] }
	for k = 1, count - 1 do
		local a, b = rails[k], rails[k + 1]
		d:quad(material, { a.top, b.top, b.back, a.back }, { 0, 1, 0 })
		d:quad(material, { a.foot, b.foot, b.top, a.top }, toward)
	end
end

function M.kerb(d, material, rails, weather, seed)
	local split = levels[d]
	if split then
		M.plain(split.far, material, rails)
		d = split.near
	end
	if stone then
		-- The same, natively: it is most of a network's vertices.
		stone.course(d, material, rails, weather, seed)
		return
	end
	local count = #rails
	if count == 0 then
		return
	end
	local first, last = rails[1], rails[count]
	-- Where to cut: the rails, the joints, and often enough to show chips.
	local cuts = {}
	for _, r in rails do
		table.insert(cuts, r.s)
	end
	local stone = math.ceil(first.s / STONE)
	while (stone * STONE) < last.s do
		local joint = stone * STONE
		table.insert(cuts, joint - 0.015)
		table.insert(cuts, joint)
		table.insert(cuts, joint + 0.015)
		stone += 1
	end
	if weather > 0 then
		local steps = math.max(math.floor((last.s - first.s) / 0.25), 0)
		for k = 1, steps - 1 do
			table.insert(cuts, first.s + (k * 0.25))
		end
	end
	local kept = {}
	for _, s in cuts do
		if s >= first.s and s <= last.s then
			table.insert(kept, s)
		end
	end
	table.sort(kept)
	cuts = {}
	for _, s in kept do
		local n = #cuts
		if n == 0 or math.abs(s - cuts[n]) >= 0.004 then
			table.insert(cuts, s)
		end
	end
	-- Zero-based.
	local rail = 0
	local section = {}
	for _, s in cuts do
		while rail + 2 < count and rails[rail + 2].s < s do
			rail += 1
		end
		local a, b = rails[rail + 1], rails[math.min(rail + 1, count - 1) + 1]
		local t = clamp((s - a.s) / math.max(b.s - a.s, 1e-4), 0, 1)
		local foot, top, back = mix32(a.foot, b.foot, t), mix32(a.top, b.top, t), mix32(a.back, b.back, t)
		local across = { (back[1] - top[1]) / KERB, (back[2] - top[2]) / KERB, (back[3] - top[3]) / KERB }
		local joint = math.abs((math.round(s / STONE) * STONE) - s) < 0.006
		local bump = noise({ s, 0.5 }, { 0.22, 1 }, seed)
		local worn = ((weather * 0.09) * math.max(bump - 0.62, 0)) * 2.5
		local chip = (0.012 + worn) + (if joint then 0.02 else 0)
		chip = math.min(chip, math.max((top[2] - foot[2]) - 0.035, 0))
		local shift = (weather * 0.02) * (noise({ s, 7.5 }, { 0.9, 1 }, seed) - 0.5)
		local lift = (weather * 0.012) * noise({ math.floor(s / STONE), 3 }, { 1, 1 }, seed)
		local function at(p, over, up)
			return {
				(p[1] + (across[1] * over)),
				((p[2] + (across[2] * over)) + up),
				(p[3] + (across[3] * over)),
			}
		end
		table.insert(section, {
			at(foot, shift, 0),
			at(top, shift, lift - chip),
			at(top, shift + chip, lift),
			at(back, 0, lift),
		})
	end
	local r = rails[1]
	local road = { r.top[1] - r.back[1], r.top[3] - r.back[3] }
	local towards = {
		{ road[1], 0, road[2] },
		{ road[1], KERB, road[2] },
		{ 0, 1, 0 },
	}
	for k = 1, #section - 1 do
		local w0, w1 = section[k], section[k + 1]
		for i = 1, 3 do
			d:quad(material, { w0[i], w1[i], w1[i + 1], w0[i + 1] }, towards[i])
		end
	end
end

function M.paved(d, profile, seed, stations, range, side, outer, dips)
	local edge, far = range[1], range[2]
	local curb, weather = profile.curb_height, profile.weather
	local back = edge + KERB * side
	local point = axis.point
	-- The curb drops to meet each crossing, easing over a meter either side.
	local low = math.min(curb, 0.05)
	local function height(s)
		local h = curb
		for _, dip in dips do
			local away = math.max(dip[1] - s, s - dip[2], 0)
			h = math.min(h, low + ((curb - low) * math.min(away, 1)))
		end
		return h
	end
	local cut = table.clone(stations)
	local from, to = stations[1].s, stations[#stations].s
	for _, dip in dips do
		for _, s in { dip[1] - 1, dip[1], dip[2], dip[2] + 1 } do
			if s > (from + 0.05) and s < (to - 0.05) then
				-- partition_point, zero-based, clamped to 1..len-1
				local i = 0
				while i < #cut and cut[i + 1].s < s do
					i += 1
				end
				i = clamp(i, 1, #cut - 1)
				local m, n = cut[i], cut[i + 1]
				local t = clamp((s - m.s) / math.max(n.s - m.s, 1e-4), 0, 1)
				local function lerp(u, v)
					return u + ((v - u) * t)
				end
				table.insert(cut, i + 1, {
					s = s,
					p = { lerp(m.p[1], n.p[1]), lerp(m.p[2], n.p[2]) },
					y = lerp(m.y, n.y),
					d = m.d,
					tilt = lerp(m.tilt, n.tilt),
					lift = lerp(m.lift, n.lift),
				})
			end
		end
	end
	stations = cut
	local rails = {}
	for _, x in stations do
		local h = height(x.s)
		table.insert(rails, { s = x.s, foot = point(x, edge, 0), top = point(x, edge, h), back = point(x, back, h) })
	end
	M.kerb(d, profile.curb, rails, weather, seed)
	if not outer then
		for k = 1, #stations - 1 do
			local w0, w1 = stations[k], stations[k + 1]
			d:quad(profile.paving, {
				point(w0, back, height(w0.s)),
				point(w1, back, height(w1.s)),
				point(w1, far, curb),
				point(w0, far, curb),
			}, { 0, 1, 0 })
		end
		return
	end
	from, to = stations[1].s, stations[#stations].s
	-- The ends stay put, to meet the intersection's corners.
	local function reach(s)
		local fade = clamp(math.min(s - from, to - s) / 1.5, 0, 1)
		return far + side * weather * fade * 0.16 * (noise({ s, 11.5 }, { 0.35, 1 }, seed) - 0.6)
	end
	for k = 1, #stations - 1 do
		local w0, w1 = stations[k], stations[k + 1]
		local parts = 1
		if weather > 0 then
			parts = math.max(math.ceil((w1.s - w0.s) / 0.35), 1)
		end
		local function at(j)
			local t = j / parts
			local s = w0.s + (w1.s - w0.s) * t
			local function pt(o, up)
				return mix(point(w0, o, up), point(w1, o, up), t)
			end
			local e = reach(s)
			local base = pt(e, 0)
			base[2] -= DEPTH
			return pt(back, height(s)), pt(e, curb), base
		end
		local toward = { -w0.d[2] * side, 0, w0.d[1] * side }
		for j = 0, parts - 1 do
			local a0, a1, a2 = at(j)
			local b0, b1, b2 = at(j + 1)
			d:quad(profile.paving, { a0, b0, b1, a1 }, { 0, 1, 0 })
			d:quad(profile.curb, { a2, b2, b1, a1 }, toward)
		end
	end
end

function M.strip(d, material, stations, range, lift)
	local near, far = range[1], range[2]
	for k = 1, #stations - 1 do
		local w0, w1 = stations[k], stations[k + 1]
		d:quad(material, {
			point(w0, near, lift),
			point(w1, near, lift),
			point(w1, far, lift),
			point(w0, far, lift),
		}, { 0, 1, 0 })
	end
end

function M.face(d, material, stations, offset, range, side)
	local bottom, top = range[1], range[2]
	-- Below the surface the sides reach the level base, so a banked road
	-- stands on a solid wedge.
	local function low(x)
		if bottom < 0 then
			return { x.p[1] - x.d[2] * offset, x.y + bottom, x.p[2] + x.d[1] * offset }
		end
		return point(x, offset, bottom)
	end
	for k = 1, #stations - 1 do
		local w0, w1 = stations[k], stations[k + 1]
		local toward = { -w0.d[2] * side, 0, w0.d[1] * side }
		d:quad(material, { low(w0), low(w1), point(w1, offset, top), point(w0, offset, top) }, toward)
	end
end

function M.fringe(d, materials, line, weather, seed)
	local top, side = materials[1], materials[2]
	local count = #line
	if count == 0 then
		return
	end
	local first, last = line[1], line[count]
	local function reach(s)
		local fade = clamp(math.min(s - first.s, last.s - s), 0, 1)
		local broken = noise({ s, 17.5 }, { 0.3, 1 }, seed) * 0.7 + noise({ s, 23.5 }, { 1.3, 1 }, seed) * 0.3
		return weather * fade * 0.22 * math.max(broken - 0.3, 0)
	end
	for k = 1, count - 1 do
		local a, b = line[k], line[k + 1]
		local parts = 1
		if weather > 0 then
			parts = math.max(math.ceil((b.s - a.s) / 0.3), 1)
		end
		local function at_k(j)
			local t = j / parts
			local p = mix(a.p, b.p, t)
			local out = { a.out[1] + (b.out[1] - a.out[1]) * t, a.out[2] + (b.out[2] - a.out[2]) * t }
			local r = reach(a.s + (b.s - a.s) * t)
			local q = { p[1] + out[1] * r, p[2], p[3] + out[2] * r }
			return p, q, { q[1], a.low + (b.low - a.low) * t, q[3] }, r
		end
		local toward = { a.out[1], 0, a.out[2] }
		for j = 0, parts - 1 do
			local mp, mq, mb, mr = at_k(j)
			local np, nq, nb, nr = at_k(j + 1)
			if mr > 1e-3 or nr > 1e-3 then
				d:quad(top, { mp, np, nq, mq }, { 0, 1, 0 })
			end
			d:quad(side, { mb, nb, nq, mq }, toward)
		end
	end
end

return M
