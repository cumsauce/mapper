-- Checks what the planting schema cannot say: an outline or points (one of
-- them) for the planting and each part, and each species' prefab or asset
-- and size order.
return function(data, kind)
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
	return nil
end
