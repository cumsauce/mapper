-- Checks what the road schema cannot say: the lane sum, layer and sweep
-- repeats, and furniture that names a prefab or an asset, not both.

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

return function(data, kind)
	local problem = profile(data.profile or {})
	if problem then
		return problem
	end
	for i, f in data.furniture or {} do
		if (f.prefab ~= nil) == (f.asset ~= nil) then
			return `furniture[{i}]: give a prefab or an asset, not both`
		end
	end
	return nil
end
