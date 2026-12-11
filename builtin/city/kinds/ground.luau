-- Checks what the ground schema cannot say: trees is 0 (none) or a spacing
-- of at least 2 m.
return function(data, kind)
	local trees = data.trees or 0
	if trees ~= 0 and trees < 2 then
		return "trees is 0 for none or a spacing of 2 to 100 m"
	end
	return nil
end
