--!strict
--[[
Where traffic wears a surface, as the `tracks` of a surface recipe
(mapper_terrain::surface::Track: {at, half, grime, polish, sink, rut, scuff,
mottle}, meters across from the middle). The engine draws any bands it is
given; which bands a car lane or a footpath leaves is the city's choice.
]]
local M = {}

-- Two tyre tracks 0.8 m either side of a lane's middle, darker, smoother
-- and sunk with age (and rutted by `rut`, 0 to 1), and an oil drip down the
-- middle that comes and goes along it.
function M.lane(at: number, rut: number?): { any }
	local function tyre(x: number)
		local t: { [string]: any } = { at = x, half = 0.4, grime = 0.14, polish = 0.16, sink = 0.012, scuff = 1 }
		if rut and rut > 0 then
			t.rut = rut
		end
		return t
	end
	return {
		tyre(at - 0.8),
		tyre(at + 0.8),
		{ at = at, half = 0.35, grime = 0.35, polish = 0.4, mottle = 1 },
	}
end

-- The tracks of every lane whose middle is in `middles`.
function M.lanes(middles: { number }, rut: number?): { any }
	local all = {}
	for _, at in middles do
		for _, t in M.lane(at, rut) do
			table.insert(all, t)
		end
	end
	return all
end

-- Feet wear a path down its middle: one broad band, smoothed more than
-- darkened, over half of `width`.
function M.walk(width: number): { any }
	return { { at = 0, half = width / 4, grime = 0.06, polish = 0.25, scuff = 0.5, mottle = 0.4 } }
end

return M
