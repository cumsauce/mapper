-- Vector helpers mirroring V2/V3 in src/generate/draw.rs.
-- 2D vectors are {x, z} (ground plane), 3D vectors are {x, y, z}; both 1-based arrays.
--   add(a, b), sub(a, b), scale(a, s), dot(a, b), cross(a, b), length(a)  (2D)
--   unit(a)   2D; {1, 0} when shorter than 1e-6
--   right(d)  {-d[2], d[1]}: to the right of a heading, seen from above, Y up
--   at(p, y)  ground point {x, z} at a height -> {x, y, z}
--   plus(a, b, s)  3D a + b * s
--   ground(p) 3D {x, y, z} -> 2D {x, z}
local M = {}

function M.add(a, b)
	return { a[1] + b[1], a[2] + b[2] }
end

function M.sub(a, b)
	return { a[1] - b[1], a[2] - b[2] }
end

function M.scale(a, s)
	return { a[1] * s, a[2] * s }
end

function M.dot(a, b)
	return a[1] * b[1] + a[2] * b[2]
end

function M.cross(a, b)
	return a[1] * b[2] - a[2] * b[1]
end

function M.length(a)
	return math.sqrt(a[1] * a[1] + a[2] * a[2])
end

function M.unit(a)
	local l = M.length(a)
	if l > 1e-6 then
		return { a[1] / l, a[2] / l }
	end
	return { 1, 0 }
end

function M.right(d)
	return { -d[2], d[1] }
end

function M.at(p, y)
	return { p[1], y, p[2] }
end

function M.plus(a, b, s)
	return { a[1] + b[1] * s, a[2] + b[2] * s, a[3] + b[3] * s }
end

function M.ground(p)
	return { p[1], p[3] }
end

return M
