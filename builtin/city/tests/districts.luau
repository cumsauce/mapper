-- The districts `city_fill` lays out (plaza, waterfront, suburb, parking with
-- car parks), water's surface and draped lots.
local places = require("test/places")

-- Water across the top of the ±50 block, a meter under the streets.
local function water()
	places.water("water", { { -90, -1, 20 }, { 90, -1, 20 }, { 90, -1, 75 }, { -90, -1, 75 } })
end

local function count(kind, group)
	local n = 0
	for _, e in map.list(kind) do
		if group == nil or e.group == group then
			n += 1
		end
	end
	return n
end

return {
	a_plaza_is_paved_round_a_fountain_or_monument = function()
		places.block(50)
		places.fill("plaza")
		local squares, features, benches, trees = 0, 0, 0, 0
		for _, e in map.list("ground") do
			if e.group == "d" and e.kind.surface == "plaza" then
				squares += 1
				for _, item in e.kind.items or {} do
					if item.kind == "fountain" or item.kind == "monument" then
						features += 1
					end
					if item.kind == "bench" then
						benches += 1
					end
					if item.kind == "tree" then
						trees += 1
					end
				end
			end
		end
		assert(squares == 1, `{squares} squares`)
		assert(features == 1, `{features} fountains or monuments`)
		assert(benches >= 3, `{benches} benches`)
		assert(trees >= 4, `{trees} trees`)
		local warnings = generated.warnings()
		assert(#warnings == 0, table.concat(warnings, "; "))
		places.evaluates()
	end,

	a_waterfront_walls_off_the_water_behind_a_promenade = function()
		places.block(50)
		water()
		places.fill("waterfront")
		local quay, beyond = nil, 0
		for _, e in map.list("ground") do
			if e.group == "d" then
				for _, item in e.kind.items or {} do
					if item.kind == "quay" then
						quay = item
					end
				end
				-- Nothing of the block's but the quay reaches the water.
				for _, p in e.kind.outline do
					if p[3] > 20 then
						beyond += 1
					end
				end
			end
		end
		assert(quay, "no quay")
		-- Along the water's edge, the water on its right (+z).
		for _, p in { quay.at, quay.to } do
			assert(p[2] >= 12 and p[2] < 20, `a quay end at z {p[2]}`)
		end
		assert(quay.at[1] < quay.to[1], `the quay runs from x {quay.at[1]} to {quay.to[1]}`)
		assert(quay.size >= 1, `the quay is {quay.size} m`)
		local buildings = count("building", "d")
		assert(buildings >= 3, `{buildings} buildings`)
		assert(beyond == 0, `{beyond} corners over the water`)
		places.evaluates()
	end,

	a_suburb_branches_cul_de_sacs_lined_with_houses = function()
		places.block(80)
		places.fill("suburb")
		local ends, single = 0, 0
		for _, e in map.list("road_node") do
			if e.group == "d" and e.kind.control == "turnaround" then
				ends += 1
				local legs = 0
				for _, r in map.list("road") do
					if r.kind.from == e.id or r.kind.to == e.id then
						legs += 1
					end
				end
				if legs == 1 then
					single += 1
				end
			end
		end
		local streets, houses = count("road", "d"), count("building", "d")
		assert(streets >= 1, `{streets} streets`)
		assert(ends >= 1, `{ends} turnarounds`)
		assert(ends == single, `{single} of {ends} turnarounds end one road`)
		assert(houses >= 12, `{houses} houses`)
		places.evaluates()
		-- Filling again replaces the streets rather than adding to them.
		places.fill("suburb")
		local again = count("road", "d")
		assert(again == streets, `{again} streets after a refill, not {streets}`)
	end,

	a_large_parking_block_gets_a_car_park_and_a_small_one_does_not = function()
		local function garages(half)
			places.reset()
			places.block(half)
			places.fill("parking")
			local n = 0
			for _, e in map.list("building") do
				if e.kind.garage ~= nil then
					n += 1
				end
			end
			return n
		end
		local large, small = garages(50), garages(28)
		assert(large == 1, `{large} car parks on the large block`)
		assert(small == 0, `{small} car parks on the small block`)
	end,

	draping_changes_no_layout_off_a_terrain = function()
		for _, district in { "downtown", "midtown", "houses", "industrial", "park" } do
			local function layout(drape)
				places.reset()
				places.block(50)
				places.fill(district, { drape = drape, lit = 0.4 })
				local out, draped = {}, 0
				for _, e in map.list() do
					if e.group == "d" then
						local k = e.kind
						if k.drape then
							draped += 1
						end
						table.insert(out, {
							id = e.id,
							type = k.type,
							y = e.transform.translation[2],
							footprint = k.footprint,
							outline = k.outline,
							floors = k.facade and k.facade.floors,
						})
					end
				end
				table.sort(out, function(a, b)
					return a.id < b.id
				end)
				return out, draped
			end
			local on, on_draped = layout(true)
			local off, off_draped = layout(false)
			assert(places.encode(on) == places.encode(off), `{district}: draping changed the layout`)
			assert(off_draped == 0, `{district}: {off_draped} draped without drape`)
			assert(on_draped > 0, `{district}: nothing draped`)
			-- Houses keep their yards, a building each.
			if district == "houses" then
				local buildings = 0
				for _, e in on do
					if e.type == "building" then
						buildings += 1
					end
				end
				assert(buildings > 3, `houses: {buildings} buildings`)
			end
		end
	end,

	water_is_a_rippled_surface_not_a_flat_color = function()
		water()
		local materials = {}
		for _, m in generated.meshes({ entity = "water" }) do
			if m.entity == "water" and m.material then
				table.insert(materials, m.material)
			end
		end
		assert(#materials > 0, "the water draws nothing")
		for _, m in materials do
			assert(
				string.sub(m, 1, 8) == "surface:" and string.find(m, '"marks":[{', 1, true),
				`water drawn as {m}`
			)
			assert(m ~= "#2d566bd0", "water drawn as a flat color")
		end
	end,

	a_draped_lot_follows_the_slope_inside_its_outline = function()
		places.hill_block()
		map.shape({ op = "city_fill", id = "m", district = "houses", seed = 4, level = false })
		local points = {}
		for _, m in generated.meshes({ entity = "m-1" }) do
			if m.entity == "m-1" then
				for _, p in m.positions do
					table.insert(points, p)
				end
			end
		end
		assert(#points > 100, `{#points} points`)
		local low, high = math.huge, -math.huge
		for _, p in points do
			low, high = math.min(low, p[2]), math.max(high, p[2])
		end
		assert(high - low > 1, `the lot spans heights {low} to {high}`)
		-- Away from its edges it lies its lift over the terrain.
		local lot = map.get("m-1")
		assert(lot and lot.kind.type == "ground", "m-1 is not a ground")
		local ring = {}
		for i, p in lot.kind.outline do
			ring[i] = { p[1], p[3] }
		end
		local checked = 0
		for _, p in points do
			if places.to_ring({ p[1], p[3] }, ring) > 3.5 then
				local ground = terrain.ground(p[1], p[3])
				assert(ground, `no terrain under ({p[1]}, {p[3]})`)
				assert(math.abs(p[2] - (ground + 0.08)) < 0.05, `({p[1]}, {p[2]}, {p[3]}) over {ground}`)
				checked += 1
			end
		end
		assert(checked > 50, `{checked} points checked`)
	end,
}
