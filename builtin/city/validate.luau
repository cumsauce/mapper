-- Checks what the kinds' schemas in plugin.json cannot say: sums, pairs that
-- depend on each other and choices between fields. Mapper runs it on every
-- road, road_node, building, ground, planting and stunt written, after the schema, and
-- refuses the entity with what this returns. See docs/generators.md.

-- A `[period, length]` repeat: the period in range, the length over 0 and at
-- most the period.
local function repeats(every, least)
	if every == nil then
		return true
	end
	local period, on = every[1], every[2]
	return period >= least and period <= 1000 and on > 0 and on <= period
end

local function profile(p)
	local lanes = (p.lanes_forward or 1) + (p.lanes_back or 1)
	if lanes < 1 or lanes > 12 then
		return "a road has 1 to 12 lanes (lanes_forward + lanes_back)"
	end
	for i, layer in p.layers or {} do
		if not repeats(layer.every_along, 0.05) or not repeats(layer.every_across, 0.05) then
			return `profile.layers[{i}]: a repeat is [period 0.05 to 1000, length over 0 and at most the period]`
		end
		if layer.shape == "triangle" and layer.points == nil then
			return `profile.layers[{i}]: a triangle needs points`
		end
	end
	for i, sweep in p.sweeps or {} do
		if (sweep.height or 0.8) <= (sweep.bottom or 0) then
			return `profile.sweeps[{i}]: height must be above bottom`
		end
		if not repeats(sweep.every, 0.2) then
			return `profile.sweeps[{i}]: every is [period 0.2 to 1000, length over 0 and at most the period]`
		end
	end
	return nil
end

return function(kind, data)
	if kind == "road" then
		local problem = profile(data.profile or {})
		if problem then
			return problem
		end
		for i, f in data.furniture or {} do
			if (f.prefab ~= nil) == (f.asset ~= nil) then
				return `furniture[{i}]: give a prefab or an asset, not both`
			end
		end
	elseif kind == "building" then
		local address = data.address
		if type(address) == "table" and type(address.street) == "string" and #address.street == 0 then
			return "address.street names the street the building fronts; it cannot be empty"
		end
		local garage = data.garage
		if type(garage) == "table" then
			if type(data.interior) == "table" then
				return "a building is a garage or has an interior, not both"
			end
			local shape = data.facade and data.facade.roof_shape
			if shape ~= nil and shape ~= "flat" then
				return "a garage's roof is a parking deck; leave facade.roof_shape flat"
			end
		end
	elseif kind == "ground" then
		local trees = data.trees or 0
		if trees ~= 0 and trees < 2 then
			return "trees is 0 for none or a spacing of 2 to 100 m"
		end
	elseif kind == "planting" then
		local area = data.outline ~= nil and #data.outline > 0
		local line = data.points ~= nil and #data.points > 0
		if area == line then
			return "a planting covers an outline (3 or more corners) or runs along points (2 or more), one of them"
		end
		for i, part in data.parts or {} do
			if (part.outline ~= nil) == (part.points ~= nil) then
				return `parts[{i}]: an outline or points, one of them`
			end
		end
		for i, s in data.species or {} do
			if s.prefab ~= nil and s.asset ~= nil then
				return `species[{i}]: give a prefab or an asset, not both`
			end
			if s.size and s.size[1] > s.size[2] then
				return `species[{i}]: size is [smallest, largest]`
			end
		end
	elseif kind == "stunt" then
		local piece = data.piece
		if piece.shape == "corkscrew" and math.abs(piece.turns) < 0.25 then
			return "a corkscrew turns 0.25 to 8 times either way"
		end
	end
	return nil
end
