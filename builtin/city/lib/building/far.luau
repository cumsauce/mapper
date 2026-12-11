-- A building's far level of detail, and its plinth, blind where a
-- neighbour stands against the wall.
local v = require("@std/vec")
local plinth = require("building/plinth")
local near = require("building/near")
local outline = require("building/outline")
local roof_lib = require("building/roof")

local touches = near.touches
-- A window with a light on.
local LIT = "glow:#ffd48a"

local M = {}

-- The kind's `plinth` (lib/building/plinth), blind where a neighbour
-- stands against the wall.
function M.plinth(d, e, facade, ring, base, others)
	plinth.draw(d, e, facade.ground, ring, base, function(p)
		return touches(others, e.id, p)
	end)
end

-- The far level export draws from the kind's `far.from_m` instead of the
-- rest: each tier's walls in their floors' colors, a strip of glass along
-- each floor, and the roof; nothing inside.
function M.far(e, facade, tiers, level, roof, clean, others)
	local d = draw.new()
	local crown = tiers[#tiers].ring
	local ground_at = near.ground_line(e, level(0))
	for t, tier in ipairs(tiers) do
		local ring = tier.ring
		local top_tier = t == #tiers
		local cap = level(tier.to)
		if facade.parapet > 0 and not (top_tier and facade.roof_shape ~= "flat") then
			cap += facade.parapet
		end
		for i = 1, #ring do
			local a, b = ring[i], ring[i % #ring + 1]
			if geo.length(a, b) >= 0.05 then
				local outward = v.scale(v.right(v.unit(v.sub(b, a))), -1)
				for floor = tier.from, tier.to - 1 do
					local wall = floor == 0 and facade.ground or facade.wall
					for k = #facade.bands, 1, -1 do
						local band = facade.bands[k]
						if floor >= (band.from or 0) and (band.to == nil or floor <= band.to) and band.wall then
							wall = band.wall
							break
						end
					end
					local low, high = level(floor), level(floor + 1)
					if floor == tier.to - 1 then
						high = cap
					end
					d:wall(wall, a, b, low, high, outward)
					-- A pane just proud of the wall in each bay, lit where the
					-- near level lights it.
					local width = geo.length(a, b)
					local along = v.unit(v.sub(b, a))
					local function proud(s)
						return v.add(v.add(a, v.scale(along, s)), v.scale(outward, 0.03))
					end
					local bays = math.max(1, math.floor(width / facade.bay))
					local bay = width / bays
					local shop = floor == 0 and facade.shopfront
					local wide = math.min(shop and bay - 0.5 or facade.window_width, bay - 0.2)
					local sill = shop and 0.4 or facade.sill
					local tall = shop and level(1) - low - 1.2 or facade.window_height
					tall = math.min(tall, level(floor + 1) - low - sill - 0.2)
					if wide > 0.2 and tall > 0.2 then
						for n = 0, bays - 1 do
							local tag = string.format("%d-%d-%d-%d", t - 1, i - 1, floor, n)
							local lit = (geo.seed(e.id .. "/" .. tag) % 1000) / 1000 < facade.lit
							local middle = (n + 0.5) * bay
							local pane = lit and LIT or facade.glass
							-- None where a neighbour stands against the wall.
							local here = v.add(a, v.scale(along, middle))
							local blind = touches(others, e.id, here)
								or (ground_at ~= nil and ground_at(here) > low + sill - 0.05)
							if not blind then
								d:wall(pane, proud(middle - wide / 2), proud(middle + wide / 2), low + sill, low + sill + tall, outward)
							end
						end
					end
				end
			end
		end
		if not top_tier then
			d:floor(facade.roof, ring, level(tier.to))
		end
	end
	if facade.roof_shape == "mansard" then
		local cap = outline.inset(crown, math.max(facade.roof_height * 0.6, 0.3))
		local high = roof + facade.roof_height
		for i = 1, #crown do
			local j = i % #crown + 1
			local out = v.scale(v.right(v.unit(v.sub(crown[j], crown[i]))), -1)
			d:quad(
				facade.roof,
				{ v.at(crown[i], roof), v.at(crown[j], roof), v.at(cap[j], high), v.at(cap[i], high) },
				{ out[1], 0.5, out[2] }
			)
		end
		d:floor(facade.roof, cap, high)
	elseif (facade.roof_shape == "gable" or facade.roof_shape == "hip") and #crown == 4 then
		roof_lib.pitched(d, crown, roof, facade)
	elseif (facade.roof_shape == "gable" or facade.roof_shape == "hip") and roof_lib.skeletal(d, crown, roof, facade) then
		-- Drawn over any footprint from its skeleton.
	else
		d:floor(facade.roof, crown, roof)
	end
	M.plinth(d, e, facade, tiers[1].ring, level(0), others)
	d:weather(e.id, facade.weather, 0, clean)
	d:emit(e.id, e.name, e.group, "far")
end

return M
