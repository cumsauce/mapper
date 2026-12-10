-- Questions about the roads on the live map, for the city ops and reports.
--
--   local query = require("ops/query")
--   query.path(id)      a road's control points, or nil
--   query.paths()       every road joining two intersections: {id, entity, points}
--   query.blocks()      ground the roads enclose: {corners, area_m2, y, roads}
local util = require("road/util")

local M = {}

-- A road's control points: its two ends and the points between, or nil when
-- `id` is not a road between two intersections (a ramp's `to` is a road).
function M.path(id)
	local e = map.get(id)
	if not e or e.kind.type ~= "road" then
		return nil
	end
	local k = e.kind
	local function at(name)
		local found = name and map.get(name)
		return found and found.kind.type == "road_node" and found.transform.translation
	end
	local first, last = at(k.from), at(k.to)
	if not first or not last then
		return nil
	end
	local points = { first }
	for _, p in k.via or {} do
		points[#points + 1] = p
	end
	points[#points + 1] = last
	return points
end

-- Ground enclosed by roads, inside their sidewalks, largest first: {corners,
-- area_m2, y, roads}.
function M.blocks()
	local presets = require("road/presets")
	local edges = {}
	for _, e in map.list("road") do
		local points = M.path(e.id)
		if points then
			local profile = presets.profile(e.kind.profile)
			edges[#edges + 1] = {
				id = e.id,
				a = e.kind.from,
				b = e.kind.to,
				points = points,
				inset = (presets.width(profile) / 2) + profile.sidewalk,
			}
		end
	end
	if #edges == 0 then
		return {}
	end
	local faces = geo.faces(edges)
	for _, face in faces do
		face.roads = face.ids
	end
	return faces
end

function M.paths()
	local out = {}
	for _, e in map.list("road") do
		local points = M.path(e.id)
		if points then
			out[#out + 1] = { id = e.id, entity = e, points = points }
		end
	end
	return out
end

return M
