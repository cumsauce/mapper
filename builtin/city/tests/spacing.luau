-- The items an op lays out on grounds keep clear of each other: no lamp in a
-- tree's canopy, no bench on a kiosk (lib/lot/spacing).
local places = require("test/places")
local spacing = require("lot/spacing")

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
}
