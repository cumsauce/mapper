-- Waterfront fills beside water of any shape: quays traced along the shore,
-- mitred at bends, and a promenade of even width behind them.
local places = require("test/places")

-- The quay items of group `d`'s grounds.
local function quays()
	local found = {}
	for _, e in map.list("ground") do
		if e.group == "d" then
			for _, item in e.kind.items or {} do
				if item.kind == "quay" then
					table.insert(found, item)
				end
			end
		end
	end
	return found
end

return {
	a_quay_follows_a_bent_river = function()
		places.block(50)
		-- The water's edge bends: z = 12 at x = 0, rising to 30 at x = ±90.
		local edge = { { -90, 30 }, { 0, 12 }, { 90, 30 } }
		places.water("water", { { -90, -1, 30 }, { 0, -1, 12 }, { 90, -1, 30 }, { 90, -1, 75 }, { -90, -1, 75 } })
		places.fill("waterfront")
		local walls, walks = quays(), 0
		for _, e in map.list("ground") do
			if e.group == "d" then
				for _, w in e.kind.walks or {} do
					if w.kind == "promenade" then
						walks += 1
					end
				end
			end
		end
		assert(#walls >= 2, `a bent quay has more than one wall: {#walls}`)
		local low, high = math.huge, -math.huge
		for i, quay in walls do
			local a, b = quay.at, quay.to
			-- The water lies to the right of each wall (+z here).
			assert(b[1] - a[1] > 0, `wall {i} runs from x {a[1]} to {b[1]}`)
			for k = 0, 8 do
				local t = k / 8
				local p = { a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t }
				local gap = places.to_line(p, edge)
				-- 1.5 m back from the water along the way to it, within the
				-- simplification's tolerance.
				assert(gap >= 1.0 and gap < 2.0, `({p[1]}, {p[2]}) is {gap} m from the water`)
				low, high = math.min(low, p[1]), math.max(high, p[1])
			end
		end
		assert(low < -35 and high > 35, `the quay runs from x {low} to {high}`)
		assert(walks == 1, `{walks} promenades`)
		places.evaluates()
	end,

	quay_pieces_meet_mitred_at_a_bend = function()
		places.bent_waterfront()
		local v = require("@std/vec")
		local models = require("lot/models")
		local items = {}
		for _, e in map.list("ground") do
			if e.group == "d" then
				for _, item in e.kind.items or {} do
					table.insert(items, item)
				end
			end
		end
		local joints = models.joints(items, function(q)
			return q
		end)
		local bends, worst = 0, 0
		for i, item in items do
			if item.kind == "quay" then
				for k, other in items do
					if k ~= i and other.kind == "quay" and v.length(v.sub(other.at, item.to)) < 0.01 then
						local d1 = v.unit(v.sub(item.to, item.at))
						local d2 = v.unit(v.sub(other.to, other.at))
						if math.abs(v.cross(d1, d2)) > math.sin(math.rad(1)) then
							bends += 1
						end
						local c1 = models.coping(item.at, item.to, joints[i].before, joints[i].after, 0.3)
						local c2 = models.coping(other.at, other.to, joints[k].before, joints[k].after, 0.3)
						worst = math.max(worst, v.length(v.sub(c1[2], c2[1])), v.length(v.sub(c1[3], c2[4])))
					end
				end
			end
		end
		assert(bends >= 1, `{bends} bends`)
		assert(worst < 0.02, `copings meet {worst} m apart`)
	end,

	a_promenade_keeps_its_width_along_a_bent_quay = function()
		places.bent_waterfront()
		places.assert_even_promenade("bent")
	end,

	a_promenade_keeps_its_width_round_a_hairpin = function()
		-- The water's edge turns 150 degrees: a notch into the land, its sides
		-- 75 degrees off the block's side, and a spit of land the same shape.
		local shapes = {
			notch = {
				{ -90, -1, 30 },
				{ -12, -1, 30 },
				{ 0, -1, -15 },
				{ 12, -1, 30 },
				{ 90, -1, 30 },
				{ 90, -1, 75 },
				{ -90, -1, 75 },
			},
			spit = {
				{ -90, -1, -5 },
				{ -12, -1, -5 },
				{ 0, -1, 40 },
				{ 12, -1, -5 },
				{ 90, -1, -5 },
				{ 90, -1, 75 },
				{ -90, -1, 75 },
			},
		}
		for _, name in { "notch", "spit" } do
			places.reset()
			places.waterfront_beside(shapes[name])
			places.assert_even_promenade(name)
		end
	end,

	a_quay_follows_an_inlet_round_a_pool = function()
		-- The river across the top, and an inlet down from it into the block
		-- opening into a round pool: the shore turns about 270 degrees round it.
		places.block(50)
		places.water("water", { { -90, -1, 30 }, { 90, -1, 30 }, { 90, -1, 75 }, { -90, -1, 75 } })
		places.water("inlet", { { -4, -1, 5 }, { 4, -1, 5 }, { 4, -1, 35 }, { -4, -1, 35 } })
		places.water("pool", places.circle(10))
		places.fill("waterfront")
		local v = require("@std/vec")
		local waters = {}
		for _, e in map.list("ground") do
			if e.kind.surface == "water" then
				local r = {}
				for i, p in e.kind.outline do
					r[i] = { p[1], p[3] }
				end
				table.insert(waters, r)
			end
		end
		local function to_water(p)
			local best = math.huge
			for _, r in waters do
				best = math.min(best, places.to_ring(p, r))
			end
			return best
		end
		local walls = quays()
		local low, high, deepest = math.huge, 0, math.huge
		for _, q in walls do
			for k = 0, 4 do
				local p = v.add(q.at, v.scale(v.sub(q.to, q.at), k / 4))
				local d = to_water(p)
				low, high = math.min(low, d), math.max(high, d)
				deepest = math.min(deepest, p[2])
			end
		end
		-- How far the quay's heading swings along each chain of pieces
		-- meeting end to start.
		local after = {}
		for i, a in walls do
			for j, b in walls do
				if i ~= j and v.length(v.sub(a.to, b.at)) < 0.01 then
					after[i] = j
				end
			end
		end
		local most = 0
		for i in walls do
			local heading, low_, high_ = 0, 0, 0
			local k, steps = i, 0
			while after[k] and steps < #walls do
				local a, b = walls[k], walls[after[k]]
				local d1, d2 = v.unit(v.sub(a.to, a.at)), v.unit(v.sub(b.to, b.at))
				heading += math.deg(math.atan2(v.cross(d1, d2), v.dot(d1, d2)))
				low_, high_ = math.min(low_, heading), math.max(high_, heading)
				k, steps = after[k], steps + 1
			end
			most = math.max(most, high_ - low_)
		end
		assert(#walls >= 8, `{#walls} quay pieces`)
		-- 1.5 m back from the water all along, within half a meter.
		assert(low > 1.0 and high < 2.0, `the quay is {low} to {high} m from the water`)
		-- Round the pool's far side.
		assert(deepest < -10.5, `the quay reaches z {deepest}`)
		assert(most > 250, `the quay turns {most} degrees`)
		places.assert_even_promenade("inlet")
	end,

	a_pond_off_the_middle_of_a_block_still_gets_its_quay = function()
		-- A large pond 4 m off the middle (as a wider road on one side shifts
		-- the block): it was taken for water beside the block, found too little
		-- land on that side and paved over.
		places.block(50)
		local ring = {}
		for _, p in places.circle(28) do
			ring[#ring + 1] = { p[1], p[2], p[3] + 4 }
		end
		places.water("pond", ring)
		places.fill("waterfront")
		local walls = quays()
		assert(#walls >= 8, `{#walls} quay pieces round an off-centre pond`)
	end,

	a_pond_inside_a_block_is_left_open_with_a_quay_round_it = function()
		places.block(50)
		places.water("pond", places.circle(10))
		places.fill("waterfront")
		local holed = 0
		for _, e in map.list("ground") do
			if e.group == "d" and e.kind.holes then
				holed += 1
			end
		end
		local walls = quays()
		assert(#walls >= 8, `{#walls} quay pieces`)
		assert(holed >= 1, `{holed} holed grounds`)
		for _, q in walls do
			for _, p in { q.at, q.to } do
				-- 1.5 m out from the pond's 10 m edge (its sides cut the circle a
				-- little), within half a meter.
				local r = math.sqrt(p[1] * p[1] + p[2] * p[2])
				assert(math.abs(r - 11.5) < 0.5, `a quay end is {r} m from the pond's middle`)
			end
		end
		-- Nothing of the block's is drawn over the pond's middle.
		local meshes = 0
		for _, mesh in generated.meshes() do
			if string.sub(mesh.entity, 1, 2) == "d-" then
				meshes += 1
				local at = mesh.positions
				for t = 1, #mesh.indices, 3 do
					local x, z = 0, 0
					for c = 0, 2 do
						local p = at[mesh.indices[t + c] + 1]
						x += p[1] / 3
						z += p[3] / 3
					end
					assert(math.sqrt(x * x + z * z) > 9, `{mesh.entity} covers the pond at ({x}, {z})`)
				end
			end
		end
		assert(meshes > 0, "the block draws nothing")
	end,

	a_terrain_under_the_water_level_gets_a_quay_along_its_contour = function()
		map.shape({ op = "terrain_create", id = "land", center = { 0, 0, 0 }, size = { 240, 240 }, spacing = 2 })
		map.shape({ op = "terrain_sculpt", id = "land", mode = "lower", at = { 0, 40 }, radius = 40, amount = 8 })
		map.shape({ op = "road", id = "x-50", points = { { -80, 0, -50 }, { 80, 0, -50 } } })
		map.shape({ op = "road", id = "x50", points = { { -80, 0, 50 }, { 80, 0, 50 } } })
		map.shape({ op = "road", id = "z-50", points = { { -50, 0, -80 }, { -50, 0, 80 } } })
		map.shape({ op = "road", id = "z50", points = { { 50, 0, -80 }, { 50, 0, 80 } } })
		places.fill("waterfront", { water_level = -2, level = false, drape = false })
		local v = require("@std/vec")
		local shore = terrain.contour("land", -2)
		local function to_shore(p)
			local best = math.huge
			for _, r in shore do
				best = math.min(best, places.to_ring(p, r))
			end
			return best
		end
		local walls = quays()
		local low, high = math.huge, 0
		for _, q in walls do
			for k = 0, 4 do
				local d = to_shore(v.add(q.at, v.scale(v.sub(q.to, q.at), k / 4)))
				low, high = math.min(low, d), math.max(high, d)
			end
		end
		assert(#walls >= 4, `{#walls} quay pieces`)
		-- 1.5 m back from the level line all along, within half a meter.
		assert(low > 1.0 and high < 2.0, `the quay is {low} to {high} m from the shore`)
	end,

	an_island_in_a_terrain_lake_is_land_with_a_quay_round_it = function()
		-- A lake 8 m deep in the block's middle, its centre raised back into
		-- an island above the water level.
		map.shape({ op = "terrain_create", id = "land", center = { 0, 0, 0 }, size = { 240, 240 }, spacing = 2 })
		map.shape({ op = "terrain_sculpt", id = "land", mode = "lower", at = { 0, 0 }, radius = 40, amount = 8 })
		map.shape({ op = "terrain_sculpt", id = "land", mode = "raise", at = { 0, 0 }, radius = 10, amount = 10 })
		places.block(50)
		local island = false
		for _, r in terrain.contour("land", -2) do
			if geo.area(r) < 0 and geo.inside({ 0, 0 }, r) then
				island = true
			end
		end
		assert(island, "the terrain has no island")
		places.fill("waterfront", { water_level = -2, level = false, drape = false })
		-- Some quay stands round the island, within its few meters of the middle.
		local near = 0
		for _, q in quays() do
			local m = { (q.at[1] + q.to[1]) / 2, (q.at[2] + q.to[2]) / 2 }
			if math.sqrt(m[1] * m[1] + m[2] * m[2]) < 12 then
				near += 1
			end
		end
		assert(near >= 3, `{near} quay pieces round the island`)
	end,

	a_walk_round_a_pond_closes_on_itself = function()
		places.block(50)
		places.water("pond", places.circle(10))
		places.fill("waterfront")
		local round = 0
		for _, e in map.list("ground") do
			if e.group == "d" then
				for _, w in e.kind.walks or {} do
					local first, last = w.points[1], w.points[#w.points]
					local far = 0
					for _, p in w.points do
						far = math.max(far, math.sqrt(p[1] * p[1] + p[2] * p[2]))
					end
					-- A promenade wholly round the pond.
					if w.kind == "promenade" and far < 25 then
						round += 1
						local gap = math.sqrt((first[1] - last[1]) ^ 2 + (first[2] - last[2]) ^ 2)
						assert(gap < 1e-3, `the walk round the pond leaves a {gap} m gap`)
					end
				end
			end
		end
		assert(round >= 1, `{round} walks round the pond`)
	end,

	the_terrain_under_a_grounds_holes_is_not_sunk = function()
		map.shape({ op = "terrain_create", id = "land", center = { 0, 0, 0 }, size = { 240, 240 }, spacing = 2 })
		places.block(50)
		places.water("pond", places.circle(10))
		places.fill("waterfront")
		local holed = false
		for _, e in map.list("ground") do
			if e.group == "d" and e.kind.holes then
				holed = true
			end
		end
		assert(holed, "no ground goes round the pond")
		-- The paving round the pond sinks the terrain; the pond's middle, in
		-- the grounds' holes, keeps it.
		local middle = terrain.height("land", 0, 0)
		assert(middle and math.abs(middle) < 1e-3, `the terrain in the pond is at {middle}`)
		local paved = terrain.height("land", -35, -35)
		assert(paved and paved < -0.1, `the terrain under the paving is at {paved}`)
	end,
}
