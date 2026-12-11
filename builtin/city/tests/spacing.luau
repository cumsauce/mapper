-- The items an op lays out on grounds keep clear of each other: no lamp in a
-- tree's canopy, no bench on a kiosk (lib/lot/spacing).
local places = require("test/places")
local spacing = require("@std/spacing")

local function apart(context)
	local items = {}
	for _, e in map.list("ground") do
		for _, it in e.kind.items or {} do
			if spacing.ROOM[it.kind] then
				items[#items + 1] = { kind = it.kind, p = { it.at[1], it.at[#it.at] } }
			end
		end
	end
	assert(#items > 0, `{context}: no items laid`)
	for i = 1, #items do
		for j = i + 1, #items do
			local a, b = items[i], items[j]
			local d = math.sqrt((a.p[1] - b.p[1]) ^ 2 + (a.p[2] - b.p[2]) ^ 2)
			local ra, rb = spacing.ROOM[a.kind], spacing.ROOM[b.kind]
			for layer = 1, 2 do
				if ra[layer] > 0 and rb[layer] > 0 and d < ra[layer] + rb[layer] - 1e-6 then
					error(`{context}: a {a.kind} and a {b.kind} {d} m apart`)
				end
			end
		end
	end
end

return {
	a_plaza_keeps_its_items_apart = function()
		for seed = 1, 4 do
			for _, e in map.list() do map.delete(e.id) end
			places.block(50 + seed)
			places.fill("plaza")
			apart(`plaza {seed}`)
		end
	end,

	a_promenade_round_a_pond_keeps_its_items_apart = function()
		places.block(60)
		places.water("pond", places.circle(22))
		places.fill("waterfront", { promenade = 12 })
		apart("a promenade round a pond")
	end,

	-- Streets with trees, benches and bins: their furniture keeps apart,
	-- where two streets meet at a corner too.
	street_furniture_keeps_apart = function()
		for _, v in { -50, 50 } do
			for _, axis in { "x", "z" } do
				local a = if axis == "x" then { -80, 0, v } else { v, 0, -80 }
				local b = if axis == "x" then { 80, 0, v } else { v, 0, 80 }
				map.shape({ op = "road", id = axis .. v, points = { a, b }, preset = "boulevard" })
			end
		end
		local items, seen = {}, {}
		for _, e in generated.entities() do
			-- A prop is one or more parts: `road#kind0-3/…`.
			local prop = string.match(e.id, "^[^/]+")
			local kind = string.match(prop, "#(%a[%a_]-)%d")
			if kind and spacing.ROOM[kind] and e.transform and not seen[prop] then
				seen[prop] = true
				local t = e.transform.translation
				items[#items + 1] = { kind = kind, p = { t[1], t[3] }, id = prop }
			end
		end
		assert(#items > 20, `{#items} street props`)
		for i = 1, #items do
			for j = i + 1, #items do
				local a, b = items[i], items[j]
				local d = math.sqrt((a.p[1] - b.p[1]) ^ 2 + (a.p[2] - b.p[2]) ^ 2)
				local ra, rb = spacing.ROOM[a.kind], spacing.ROOM[b.kind]
				for layer = 1, 2 do
					if ra[layer] > 0 and rb[layer] > 0 and d < ra[layer] + rb[layer] - 1e-6 and a.kind ~= "bus_stop" and b.kind ~= "bus_stop" then
						error(`{a.id} and {b.id} {d} m apart`)
					end
				end
			end
		end
	end,
}
