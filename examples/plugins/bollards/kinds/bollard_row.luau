-- Checks what the schema cannot say: a row must not be longer than 500 m.
return function(data, kind)
	if (data.count or 5) * (data.spacing or 2) > 500 then
		return "a row is at most 500 m long (count * spacing)"
	end
	return nil
end
