-- Stunt pieces put on roads: aligned to the axis point, heading, banking and
-- width, refused where they do not fit, and chained end to end.
local network = require("@city/road/network")
local mapctx = require("@city/ops/mapctx")

local KICKER = { shape = "kicker", length = 12, height = 3 }

local function race(points)
	map.shape({ op = "road", id = "track", preset = "race", points = points })
end

local function straight()
	race({ { -100, 0, 0 }, { 0, 0, 0 } })
end

-- Where the entity's local point is in the world.
local function at(id, p)
	return geo.transform(p, map.get(id).transform)
end

-- The world direction of the entity's local +Z.
local function heading(id)
	local a, b = at(id, { 0, 0, 0 }), at(id, { 0, 0, 1 })
	return { b[1] - a[1], b[2] - a[2], b[3] - a[3] }
end

local function near(a, b, tol, what)
	for i = 1, 3 do
		assert(math.abs(a[i] - b[i]) < tol, `{what}: {a[1]}, {a[2]}, {a[3]} is not {b[1]}, {b[2]}, {b[3]}`)
	end
end

local function refused(op, part)
	local ok, err = pcall(map.shape, op)
	assert(not ok, `{op.op} was accepted`)
	assert(string.find(tostring(err), part, 1, true), `{op.op} said {tostring(err)}, not {part}`)
end

return {
	a_piece_at_the_end_continues_the_road = function()
		straight()
		map.shape({ op = "stunt_place", id = "k", road = "track-1", at = "end", piece = KICKER })
		local e = map.get("k")
		assert(e.kind.type == "stunt", "not a stunt")
		near(e.transform.translation, { 0, 0, 0 }, 0.05, "at the road's end")
		near(heading("k"), { 1, 0, 0 }, 1e-3, "heading on from the road")
		local piece = e.kind.piece
		assert(piece.width == 10, `width {piece.width}, the road's 10 m`)
		assert(piece.material == "#3b3d40", `material {piece.material}`)
		assert(piece.trim == "#8d8b85", `trim {piece.trim}`)
		assert(#generated.meshes({ entity = "k" }) > 0, "nothing drawn")
	end,

	a_piece_at_the_start_faces_away = function()
		straight()
		map.shape({ op = "stunt_place", id = "k", road = "track-1", at = "start", piece = KICKER })
		near(map.get("k").transform.translation, { -100, 0, 0 }, 0.05, "at the road's start")
		near(heading("k"), { -1, 0, 0 }, 1e-3, "heading away from the road")
	end,

	a_distance_heads_along_the_road_and_the_caller_wins = function()
		straight()
		map.shape({
			op = "stunt_place",
			id = "k",
			road = "track-1",
			at = 40,
			gap = 5,
			piece = { shape = "loop", radius = 8, width = 4, material = "#112233", trim = "#445566" },
		})
		local e = map.get("k")
		near(e.transform.translation, { -55, 0, 0 }, 0.05, "40 m along, 5 m on")
		near(heading("k"), { 1, 0, 0 }, 1e-3, "heading along the road")
		assert(e.kind.piece.width == 4 and e.kind.piece.material == "#112233", "the caller's fields were replaced")
	end,

	a_half_pipe_fits_the_roads_width = function()
		straight()
		map.shape({
			op = "stunt_place",
			id = "h",
			road = "track-1",
			piece = { shape = "half_pipe", length = 20, radius = 4 },
		})
		local flat = map.get("h").kind.piece.flat
		assert(flat == 2, `flat {flat}: flat + two 4 m walls should be the road's 10 m`)
		assert(#generated.meshes({ entity = "h" }) > 0, "nothing drawn")
	end,

	a_banked_bend_rolls_the_piece = function()
		race({ { -100, 0, 0 }, { -30, 0, 0 }, { -30, 0, 70 } })
		local axis
		for _, r in network.new(mapctx()).roads do
			if r.id == "track-1" then
				axis = r.axis
			end
		end
		assert(axis, "no road")
		local best
		for _, st in axis.stations do
			if best == nil or math.abs(st.tilt) > math.abs(best.tilt) then
				best = st
			end
		end
		assert(math.abs(best.tilt) > 0.05, `the bend is not banked: {best.tilt}`)
		map.shape({ op = "stunt_place", id = "k", road = "track-1", at = best.s, piece = KICKER })
		-- The piece's left edge rises when the road's does.
		local o, left = at("k", { 0, 0, 0 }), at("k", { 1, 0, 0 })
		local rise = left[2] - o[2]
		assert(rise * best.tilt > 0, `roll {rise} against tilt {best.tilt}`)
		assert(math.abs(rise - math.sin(math.atan(best.tilt))) < 0.02, `roll {rise} for tilt {best.tilt}`)
		near(o, { best.p[1], best.y + best.lift, best.p[2] }, 0.05, "on the axis")
		-- Local +Z is still the way the road goes.
		local h = heading("k")
		assert(h[1] * best.d[1] + h[3] * best.d[2] > 0.99, "not heading along the road")
	end,

	refusals = function()
		straight()
		map.shape({ op = "stunt_place", id = "k", road = "track-1", piece = KICKER })
		refused({ op = "stunt_place", id = "k", road = "track-1", piece = KICKER }, "in use")
		refused({ op = "stunt_place", id = "j", road = "nope", piece = KICKER }, "not a road")
		refused({ op = "stunt_place", id = "j", road = "track-1-node-1", piece = KICKER }, "not a road")
		refused({ op = "stunt_place", id = "j", road = "track-1", at = 500, piece = KICKER }, "off the road")
		refused({ op = "stunt_place", id = "j", road = "track-1", at = -1, piece = KICKER }, "off the road")
		assert(not map.has("j"), "a refused piece was written")
	end,

	a_chain_starts_each_piece_where_the_last_ends = function()
		straight()
		local pieces = {
			{ shape = "half_pipe", length = 20, radius = 4, flat = 6 },
			{ shape = "corkscrew", width = 6, length = 40, radius = 5, turns = 1 },
			{ shape = "loop", width = 6, radius = 8 },
			{ shape = "half_pipe", length = 10, radius = 4, flat = 6 },
			{ shape = "kicker", length = 12, height = 3 },
		}
		map.shape({ op = "stunt_chain", id = "c", road = "track-1", at = "end", pieces = pieces })
		for i = 1, #pieces do
			assert(map.has(`c-{i}`), `c-{i} is missing`)
			assert(#generated.meshes({ entity = `c-{i}` }) > 0, `c-{i} draws nothing`)
		end
		near(map.get("c-1").transform.translation, { 0, 0, 0 }, 0.05, "the first piece at the road's end")
		-- The loop comes out its half width (3), the half pipe's (4 + 3) and a meter aside.
		local exits = { { 0, 0, 20 }, { 0, 0, 40 }, { 11, 0, 0 }, { 0, 0, 10 } } -- 11: the corkscrew before it is 3 wide each side
		for i, exit in exits do
			near(map.get(`c-{i + 1}`).transform.translation, at(`c-{i}`, exit), 0.05, `piece {i + 1}`)
			near(heading(`c-{i + 1}`), { 1, 0, 0 }, 1e-3, `piece {i + 1} heading`)
		end
		assert(not map.has("c-6"), "a sixth piece")
		assert(map.get("c-3").kind.piece.width == 6, "a given width was replaced")
	end,

	a_kicker_in_a_chain_needs_a_gap = function()
		straight()
		local pieces = { KICKER, { shape = "half_pipe", length = 10, radius = 4, flat = 6 } }
		refused({ op = "stunt_chain", id = "c", road = "track-1", pieces = pieces }, "gap")
		assert(not map.has("c-1"), "a refused chain left a piece")
		map.shape({ op = "stunt_chain", id = "c", road = "track-1", gap = 8, pieces = pieces })
		near(map.get("c-2").transform.translation, at("c-1", { 0, 0, 20 }), 0.05, "after the kicker and its gap")
		refused({
			op = "stunt_chain",
			id = "d",
			road = "track-1",
			pieces = { { shape = "corkscrew", width = 6, length = 40, radius = 5, turns = 0.5 }, pieces[2] },
		}, "whole turns")
		refused({ op = "stunt_chain", id = "c", road = "track-1", pieces = { pieces[2] } }, "in use")
	end,

	nothing_placed_at_an_end_z_fights_the_road = function()
		straight()
		map.shape({ op = "stunt_place", id = "a", road = "track-1", at = "start", piece = { shape = "half_pipe", length = 20, radius = 4 } })
		map.shape({
			op = "stunt_chain",
			id = "c",
			road = "track-1",
			pieces = {
				{ shape = "half_pipe", length = 20, radius = 4, flat = 6 },
				{ shape = "loop", width = 6, radius = 8 },
				{ shape = "half_pipe", length = 10, radius = 4, flat = 6 },
			},
		})
		local found = generated.coincident()
		local f = found[1]
		assert(#found == 0, `{#found} coincident pairs, the most {f and f.entity_a} and {f and f.entity_b}: {f and f.area_m2} m2 at {f and f.at[1]},{f and f.at[2]},{f and f.at[3]} facing {f and f.facing[1]},{f and f.facing[2]},{f and f.facing[3]}`)
	end,

	a_piece_mid_road_clears_the_surface = function()
		straight()
		map.shape({ op = "stunt_place", id = "m", road = "track-1", at = 50, piece = { shape = "half_pipe", length = 20, radius = 4 } })
		map.shape({ op = "stunt_place", id = "n", road = "track-1", at = 30, piece = { shape = "loop", radius = 6 } })
		local found = generated.coincident()
		local f = found[1]
		assert(#found == 0, `{#found} coincident pairs: {f and f.entity_a} and {f and f.entity_b}`)
		local o = at("m", { 0, 0, 0 })
		assert(o[2] > 0.004 and o[2] < 0.05, `lifted {o[2]} m off the surface`)
	end,

	a_following_chain_turns_with_the_road = function()
		race({ { -120, 0, 0 }, { 0, 0, 0 }, { 60, 0, 60 }, { 60, 0, 160 } })
		local road
		for _, r in network.new(mapctx()).roads do
			if r.id == "track-1" then
				road = r
			end
		end
		local len = road.axis.length
		local pieces = {}
		for i = 1, 4 do
			pieces[i] = { shape = "half_pipe", length = 30, radius = 4, flat = 6 }
		end
		map.shape({ op = "stunt_chain", id = "s", road = "track-1", at = 80, pieces = pieces })
		map.shape({ op = "stunt_chain", id = "f", road = "track-1", at = 80, follow = true, pieces = pieces })
		local ax = require("@city/road/axis")
		local straight_turn, follow_turn = 0, 0
		for i = 1, 4 do
			local h = heading(`f-{i}`)
			local base = heading("f-1")
			follow_turn = math.max(follow_turn, math.abs(math.atan2(h[1], h[3]) - math.atan2(base[1], base[3])))
			local g = heading(`s-{i}`)
			local sb = heading("s-1")
			straight_turn = math.max(straight_turn, math.abs(math.atan2(g[1], g[3]) - math.atan2(sb[1], sb[3])))
			-- Each followed piece starts on the road's axis, 30 m on from the last.
			local st = ax.sample(road.axis, 80 + (i - 1) * 30.0)
			local t = map.get(`f-{i}`).transform.translation
			assert(math.abs(t[1] - st.p[1]) < 0.05 and math.abs(t[3] - st.p[2]) < 0.05, `piece {i} off the axis`)
		end
		assert(straight_turn < 1e-3, "a plain chain turned")
		assert(follow_turn > 0.2, `a following chain barely turned: {follow_turn} rad`)
		assert(len > 200, `road {len}`)
	end,

	a_chain_can_refuse_pieces_that_turn_too_sharply = function()
		map.shape({ op = "road", id = "track", preset = "race", points = { { 0, 0, 0 }, { 150, 0, 0 }, { 190, 0, 80 }, { 120, 0, 150 } } })
		local pieces = {}
		for i = 1, 4 do
			pieces[i] = { shape = "half_pipe", length = 30, radius = 3 }
		end
		refused({ op = "stunt_chain", id = "a", road = "track-1", at = 100, follow = true, max_turn = 3, pieces = pieces }, "max_turn")
		map.shape({ op = "stunt_chain", id = "b", road = "track-1", at = 100, follow = true, max_turn = 90, pieces = pieces })
		assert(map.get("b-4"), "a loose limit refused the chain")
	end,

	following_needs_a_distance_and_enough_road = function()
		straight()
		local pieces = { { shape = "half_pipe", length = 30, radius = 4 } }
		refused({ op = "stunt_chain", id = "a", road = "track-1", follow = true, pieces = pieces }, "follow")
		refused({ op = "stunt_chain", id = "a", road = "track-1", at = "start", follow = true, pieces = pieces }, "follow")
		refused({ op = "stunt_chain", id = "a", road = "track-1", at = 90, follow = true, pieces = pieces }, "road")
		assert(not map.has("a-1"), "a refused chain left a piece")
	end,
}
