-- Checks what the building schema cannot say: a named street is not empty,
-- and a garage has no interior and a flat (deck) roof.
return function(data, kind)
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
	return nil
end
