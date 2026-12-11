-- The `road_footbridge` op: a deck clear of the traffic, spanning the road,
-- steps that reach the ground, and nothing that z-fights.
local t = require("test/streets")

-- The brushes of group `id` by their ID suffix after "<id>-".
local function parts(id)
	local out = {}
	for _, e in map.find({ group = id }) do
		out[string.sub(e.id, #id + 2)] = e
	end
	return out
end

-- {lo, hi} of a brush along world Y.
local function span_y(e)
	local y, h = e.transform.translation[2], e.kind.size[2]
	return y - h / 2, y + h / 2
end

local function road_east()
	t.shape({ t.road("main", { { -60, 0, 0 }, { 60, 0, 0 } }) })
end

return {
	the_deck_clears_the_road_and_spans_it = function()
		road_east()
		map.shape({ op = "road_footbridge", id = "fb", over = "main-1" })
		local p = parts("fb")
		local lo, hi = span_y(p.deck)
		assert(lo >= 5.2 - 1e-6, `deck underside at {lo}`)
		assert(hi - lo > 0.1, "deck has no thickness")
		-- Square to an east-west road, so it runs along Z.
		local size = p.deck.kind.size
		local profile = require("road/presets").profile(map.get("main-1").kind.profile)
		local half = require("road/presets").width(profile) / 2 + profile.sidewalk
		assert(size[3] >= half * 2, `deck {size[3]} m long over a road {half * 2} m wide`)
		assert(math.abs(size[1] - 3) < 1e-6, `deck {size[1]} m wide`)
	end,

	clearance_and_width_are_taken = function()
		road_east()
		map.shape({ op = "road_footbridge", id = "fb", over = "main-1", clearance = 7, width = 4 })
		local p = parts("fb")
		local lo = span_y(p.deck)
		assert(lo >= 7 - 1e-6, `deck underside at {lo}`)
		assert(math.abs(p.deck.kind.size[1] - 4) < 1e-6)
	end,

	both_ends_come_down_to_the_ground = function()
		road_east()
		map.shape({ op = "road_footbridge", id = "fb", over = "main-1" })
		local p = parts("fb")
		for _, side in { 1, 2 } do
			local lowest, last, reach = math.huge, nil, 0
			for name, e in p do
				if string.find(name, `step-{side}-`, 1, true) == 1 then
					local lo, hi = span_y(e)
					assert(math.abs(lo) < 1e-6, `{name} floats at {lo}`)
					last = if last == nil or hi < last then hi else last
					lowest = math.min(lowest, hi)
					reach = math.max(reach, math.abs(e.transform.translation[3]))
				end
			end
			assert(last ~= nil, `no steps at end {side}`)
			-- The last tread is a riser or less above the ground.
			assert(lowest <= 0.5, `steps stop {lowest} m up`)
			assert(reach > math.abs(p.deck.transform.translation[3]) + 1, "steps do not leave the deck")
		end
		-- Each step is no higher than a stair riser over the next.
		local tops = {}
		for name, e in p do
			if string.find(name, "step-1-", 1, true) == 1 then
				local _, hi = span_y(e)
				table.insert(tops, hi)
			end
		end
		table.sort(tops)
		for i = 2, #tops do
			assert(tops[i] - tops[i - 1] <= 0.2, `riser of {tops[i] - tops[i - 1]} m`)
		end
	end,

	a_point_and_a_heading_place_it = function()
		road_east()
		map.shape({ op = "road_footbridge", id = "fb", over = { 20, 3 } })
		local x = map.get("fb-deck").transform.translation[1]
		assert(math.abs(x - 20) < 1, `deck at x {x}`)
		map.shape({ op = "road_footbridge", id = "gb", over = "main-1", across = 60 })
		local rot = map.get("gb-deck").transform.rotation[2]
		assert(math.abs(rot - math.rad(60)) < 1e-6)
		local err = t.fails({ op = "road_footbridge", id = "hb", over = "main-1", across = 90 })
		assert(string.find(err, "along the road", 1, true), err)
	end,

	an_id_in_use_is_refused = function()
		road_east()
		map.shape({ op = "road_footbridge", id = "fb", over = "main-1" })
		t.fails({ op = "road_footbridge", id = "fb", over = "main-1" })
	end,

	a_footbridge_does_not_z_fight = function()
		road_east()
		map.shape({ op = "road_footbridge", id = "fb", over = "main-1" })
		local found = generated.coincident()
		assert(#found == 0, `{#found} pairs coincide`)
	end,

	its_walk_joins_the_ground_over_the_deck = function()
		road_east()
		map.shape({ op = "road_footbridge", id = "fb", over = "main-1" })
		local segs = {}
		for _, w in generated.data("walks") or {} do
			if w.owner == "fb-walk" then
				segs[#segs + 1] = w
			end
		end
		assert(#segs >= 6, `{#segs} walk segments`)
		local lo, hi = math.huge, -math.huge
		for _, w in segs do
			assert(w.kind == "bridge", w.kind)
			for _, p in { w.a, w.b } do
				lo, hi = math.min(lo, p[2]), math.max(hi, p[2])
			end
		end
		-- Ends on the ground, the middle at the deck's top.
		assert(lo < 1, `lowest walk point {lo}`)
		assert(hi >= 5.2 + 0.4 - 1e-6, `highest walk point {hi}`)
		-- One continuous route: each segment starts where the last ended.
		for i = 2, #segs do
			local a, b = segs[i - 1].b, segs[i].a
			assert(math.abs(a[1] - b[1]) + math.abs(a[2] - b[2]) + math.abs(a[3] - b[3]) < 1e-6, `gap at segment {i}`)
		end
	end,
}
