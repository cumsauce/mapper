-- Boxes, walls and stairs of the inside.
local v = require("@std/vec")
local C = require("interior/consts")
local M = {}

-- The parts of `outer` ({u0, u1, v0, v1}) not covered by any hole.
function M.around(outer, holes)
	local function cuts(low)
		local at = { outer[low], outer[low + 1] }
		for _, h in ipairs(holes) do
			for _, x in ipairs({ h[low], h[low + 1] }) do
				if x > outer[low] and x < outer[low + 1] then
					at[#at + 1] = x
				end
			end
		end
		table.sort(at)
		return at
	end
	local us, vs = cuts(1), cuts(3)
	local out = {}
	for j = 1, #vs - 1 do
		for i = 1, #us - 1 do
			local mu, mv = (us[i] + us[i + 1]) / 2, (vs[j] + vs[j + 1]) / 2
			local open = false
			for _, h in ipairs(holes) do
				if mu > h[1] and mu < h[2] and mv > h[3] and mv < h[4] then
					open = true
					break
				end
			end
			if not open and us[i + 1] - us[i] > 0.01 and vs[j + 1] - vs[j] > 0.01 then
				out[#out + 1] = { us[i], us[i + 1], vs[j], vs[j + 1] }
			end
		end
	end
	return out
end

-- A wall from `a` to `b` in plan, from `low` to `high`.
function M.slab(drawing, frame, span, low, high)
	local a, b = span[1], span[2]
	local side = v.scale(v.right(v.unit(v.sub(b, a))), C.WALL / 2)
	local ring = { v.add(a, side), v.add(b, side), v.sub(b, side), v.sub(a, side) }
	local function p(q, y)
		return frame.at(q[1], q[2], y)
	end
	local middle = v.scale(v.add(a, b), 0.5)
	for i = 0, 3 do
		local x, y = ring[i + 1], ring[(i + 1) % 4 + 1]
		local out = v.sub(v.scale(v.add(x, y), 0.5), middle)
		-- Of a long face, only the part across the wall counts.
		if i % 2 == 0 then
			local along = v.unit(v.sub(b, a))
			out = v.sub(out, v.scale(along, v.dot(out, along)))
		end
		drawing:quad(C.PLASTER, { p(x, low), p(y, low), p(y, high), p(x, high) }, frame.toward(out[1], out[2], 0))
	end
	for _, s in ipairs({ { high, 1 }, { low, -1 } }) do
		drawing:quad(C.PLASTER, { p(ring[1], s[1]), p(ring[2], s[1]), p(ring[3], s[1]), p(ring[4], s[1]) }, { 0, s[2], 0 })
	end
end

-- A solid box {u0, u1, v0, v1} from `low` to `high`.
function M.block(drawing, frame, material, r, low, high)
	local u0, u1, v0, v1 = r[1], r[2], r[3], r[4]
	local function p(u, w, y)
		return frame.at(u, w, y)
	end
	local sides = {
		{ u0, v0, u1, v0, 0, -1 },
		{ u1, v0, u1, v1, 1, 0 },
		{ u1, v1, u0, v1, 0, 1 },
		{ u0, v1, u0, v0, -1, 0 },
	}
	for _, s in ipairs(sides) do
		drawing:quad(
			material,
			{ p(s[1], s[2], low), p(s[3], s[4], low), p(s[3], s[4], high), p(s[1], s[2], high) },
			frame.toward(s[5], s[6], 0)
		)
	end
	for _, s in ipairs({ { high, 1 }, { low, -1 } }) do
		local y = s[1]
		drawing:quad(material, { p(u0, v0, y), p(u1, v0, y), p(u1, v1, y), p(u0, v1, y) }, { 0, s[2], 0 })
	end
end

-- A solid of a convex plan `ring` (wound with positive area) from `low` to
-- `high`; its upper face in `top` if given, with the plan [u, v] as its
-- surface coordinates (for a surface sheet such as a worn floor).
function M.prism(drawing, frame, material, ring, low, high, top)
	local n = #ring
	for i = 1, n do
		local a, b = ring[i], ring[i % n + 1]
		if v.length(v.sub(b, a)) > 1e-4 then
			local out = v.scale(v.right(v.unit(v.sub(b, a))), -1)
			drawing:quad(
				material,
				{ frame.at(a[1], a[2], low), frame.at(b[1], b[2], low), frame.at(b[1], b[2], high), frame.at(a[1], a[2], high) },
				frame.toward(out[1], out[2], 0)
			)
		end
	end
	for _, s in ipairs({ { high, 1 }, { low, -1 } }) do
		local y = s[1]
		for k = 2, n - 1 do
			local a, b, c = ring[1], ring[k], ring[k + 1]
			local p = { frame.at(a[1], a[2], y), frame.at(b[1], b[2], y), frame.at(c[1], c[2], y) }
			if top and s[2] > 0 and top ~= material then
				-- A repeated corner pads the triangle out to a quad.
				drawing:textured(top, { p[1], p[2], p[3], p[3] }, { a, b, c, c }, { 0, 1, 0 })
			else
				drawing:triangle(material, p, { 0, s[2], 0 })
			end
		end
	end
end

-- A switchback from `base` up `height`: out along one flight to a landing at
-- half height, and back along the other to the landing that runs to `back`
-- (the frame's back wall if nil).
function M.flights(drawing, frame, at, base, height, back)
	local u, w = at[1], at[2]
	local steps = math.ceil(height / 2 / C.RISE)
	local rise = height / 2 / steps
	local start = w + C.LANDING
	local last = start + steps * C.TREAD
	for i = 0, steps - 1 do
		local top = base + rise * (i + 1)
		local a = start + C.TREAD * i
		M.block(drawing, frame, C.STEP, { u, u + C.FLIGHT, a, a + C.TREAD }, math.max(top - 0.35, base), top)
		top = base + height / 2 + rise * (i + 1)
		a = last - C.TREAD * (i + 1)
		M.block(drawing, frame, C.STEP, { u + C.SHAFT - C.FLIGHT, u + C.SHAFT, a, a + C.TREAD }, top - 0.35, top)
	end
	local half = base + height / 2
	M.block(drawing, frame, C.STEP, { u, u + C.SHAFT, last, back or frame.depth - C.SHELL }, half - C.SLAB, half)
	-- A spine between the flights, so nothing is walked off sideways.
	M.block(drawing, frame, C.PLASTER, { u + C.FLIGHT, u + C.SHAFT - C.FLIGHT, start, last }, base, base + height)
end

return M
