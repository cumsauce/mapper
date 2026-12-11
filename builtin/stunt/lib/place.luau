-- Putting stunt pieces on a road: the road's axis point, heading, grade and
-- banking become the entity's transform, so a piece's +Z runs along the road.
--
--   local place = require("place")
--   place.road(id)                    the road as the city draws it, or an error
--   place.frame(road, at, gap)        {translation, rotation, x, y, z}: where a piece starts
--   place.piece(road, piece)          the piece with the road's width and colours filled in
--   place.exit(piece, gap)            where the piece ends, in its own frame: {x, y, z}
--   place.world(frame, local)         a point in a frame's own axes, in the world
--   place.free(id)                    errors when `id` is in use
local network = require("@city/road/network")
local mapctx = require("@city/ops/mapctx")
local presets = require("@city/road/presets")
local ax = require("@city/road/axis")

local M = {}

-- A piece put on the road's surface lifts this much so its flat faces clear
-- the road's (the audit flags faces within 2 mm).
local LIFT = 0.006

local function fail(text)
	error(text, 0)
end

local function cross(a, b)
	return { a[2] * b[3] - a[3] * b[2], a[3] * b[1] - a[1] * b[3], a[1] * b[2] - a[2] * b[1] }
end

function M.fail(text)
	fail(text)
end

function M.free(id)
	if type(id) ~= "string" or id == "" then
		fail("give an id")
	end
	if map.has(id) then
		fail(`\`{id}\` is already in use`)
	end
end

-- The network's road `id`: its axis (graded and banked), profile and width.
function M.road(id)
	local e = type(id) == "string" and map.get(id)
	if not e or e.kind.type ~= "road" then
		fail(`\`{tostring(id)}\` is not a road`)
	end
	for _, r in network.new(mapctx()).roads do
		if r.id == id then
			return r
		end
	end
	fail(`road \`{id}\` is not drawn (see the roads report)`)
end

-- Intrinsic XYZ euler angles of the rotation whose columns are x, y, z.
local function euler(x, y, z, heading)
	local flat = math.abs(z[2]) < 1e-6 and math.abs(x[2]) < 1e-6
	if flat then
		return { 0, heading, 0 }
	end
	return {
		math.atan2(-z[2], z[3]),
		math.asin(math.clamp(z[1], -1, 1)),
		math.atan2(-y[1], x[1]),
	}
end

-- The frame a piece starts in. `at`: "start" (the piece heads away from the
-- road), "end" (it continues the road) or meters from the start, heading
-- the way the road goes. `gap` moves the start that far on from there,
-- straight on past an end. A piece put at meters along the road is lifted 6 mm
-- off the surface. x is the piece's left, y its up, z its heading.
function M.frame(road, at, gap)
	local axis = road.axis
	local len = axis.length
	local s, sign
	if at == "start" then
		s, sign = 0, -1
	elseif at == "end" then
		s, sign = len, 1
	elseif type(at) == "number" then
		if at < 0 or at > len then
			fail(`at {at} is off the road: it is {string.format("%.1f", len)} m long`)
		end
		s, sign = at, 1
	else
		fail('at is "start", "end" or meters along the road')
	end
	gap = gap or 0
	local want = s + sign * gap
	local s1 = math.clamp(want, 0, len)
	local over = want - s1
	local st = ax.sample(axis, s1)
	local d = { st.d[1] * sign, st.d[2] * sign }
	local p = { st.p[1] + st.d[1] * over, st.p[2] + st.d[2] * over }
	local a, b = ax.sample(axis, math.max(s1 - 1, 0)), ax.sample(axis, math.min(s1 + 1, len))
	local run = math.sqrt((b.p[1] - a.p[1]) ^ 2 + (b.p[2] - a.p[2]) ^ 2)
	local pitch = if run > 1e-6 then math.atan2(b.y - a.y, run) * sign else 0
	-- Positive tilt is the right edge low: the left edge rises. Heading the
	-- other way swaps the sides.
	local roll = math.atan(st.tilt) * sign
	local h = math.atan2(d[1], d[2])
	local cp, sp = math.cos(pitch), math.sin(pitch)
	local f = { cp * math.sin(h), sp, cp * math.cos(h) }
	local left = { math.cos(h), 0, -math.sin(h) }
	local up = cross(f, left)
	local cr, sr = math.cos(roll), math.sin(roll)
	local x = { left[1] * cr + up[1] * sr, left[2] * cr + up[2] * sr, left[3] * cr + up[3] * sr }
	local y = { up[1] * cr - left[1] * sr, up[2] * cr - left[2] * sr, up[3] * cr - left[3] * sr }
	return {
		translation = { p[1], st.y + st.lift + (if type(at) == "number" then LIFT else 0), p[2] },
		rotation = euler(x, y, f, h),
		x = x,
		y = y,
		z = f,
		heading = h,
	}
end

-- A point in the frame's own axes (x left, y up, z ahead), in the world.
function M.world(frame, at)
	local t = frame.translation
	return {
		t[1] + frame.x[1] * at[1] + frame.y[1] * at[2] + frame.z[1] * at[3],
		t[2] + frame.x[2] * at[1] + frame.y[2] * at[2] + frame.z[2] * at[3],
		t[3] + frame.x[3] * at[1] + frame.y[3] * at[2] + frame.z[3] * at[3],
	}
end

-- The piece with what the caller left out taken from the road: the road's
-- width (a half pipe's flat is that less its two curved walls, so the whole
-- piece is as wide as the road), its asphalt and its curb colour.
function M.piece(road, piece)
	if type(piece) ~= "table" or piece.shape == nil then
		fail("a piece is an object with a `shape`")
	end
	local out = {}
	for k, v in piece do
		out[k] = v
	end
	local width = presets.width(road.profile)
	if out.shape == "half_pipe" then
		out.flat = out.flat or math.max(1, width - 2 * (out.radius or 0))
	else
		out.width = out.width or width
	end
	out.material = out.material or road.profile.asphalt
	out.trim = out.trim or road.profile.curb
	return out
end

-- Where a piece's end is, in its own frame, for the next piece to start from.
-- A kicker leaves the ground at its lip, so what follows starts back at the
-- road's level `gap` meters on; a corkscrew ends upright only after whole
-- turns; a loop comes out `shift` to the side (by default its half width,
-- the next piece's half width and a meter).
-- How far a piece reaches to each side of its centre line.
function M.half_wide(piece)
	if piece.shape == "half_pipe" then
		return piece.flat / 2 + piece.radius
	end
	return (piece.width or 0) / 2
end

-- `next` and `before` are the pieces that follow and precede it, if any: a
-- loop comes out far enough to the side to clear both (its exit end sits in
-- the plane where the piece before it ends).
local function exit_raw(piece, gap, last, next, before)
	local shape = piece.shape
	if shape == "kicker" then
		if not last and not (gap and gap > 0) then
			fail("a kicker launches: give a `gap` over 0 before the piece after it")
		end
		return { 0, 0, piece.length + (gap or 0) }
	elseif shape == "loop" then
		local half = piece.width / 2
		local clear = math.max(if next then M.half_wide(next) else half, if before then M.half_wide(before) else 0)
		return { piece.shift or (half + clear + 1), 0, 0 }
	elseif shape == "corkscrew" then
		if not last and math.abs(piece.turns - math.round(piece.turns)) > 1e-6 then
			fail("a corkscrew ends rolled unless it makes whole turns: only a last piece may turn a fraction")
		end
		return { 0, 0, piece.length }
	elseif shape == "half_pipe" then
		return { 0, 0, piece.length }
	end
	fail(`unknown piece shape \`{tostring(shape)}\``)
end

-- Pieces that meet exactly share a plane and their faces would z-fight, so a
-- chain leaves a 4 mm seam between them.
local SEAM = 0.004

function M.exit(piece, gap, last, next, before)
	local e = exit_raw(piece, gap, last, next, before)
	return { e[1] + (if e[1] ~= 0 then SEAM else 0), e[2], e[3] + (if e[3] ~= 0 then SEAM else 0) }
end

function M.entity(id, name, frame, piece, at)
	return {
		id = id,
		name = name,
		transform = {
			translation = at or frame.translation,
			rotation = frame.rotation,
			scale = { 1, 1, 1 },
		},
		kind = { type = "stunt", piece = piece },
	}
end

return M
