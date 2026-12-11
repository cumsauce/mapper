-- What stunt pieces draw and which ones their kind refuses.
local function top(meshes)
	local y = -math.huge
	for _, m in meshes do
		for _, p in m.positions do
			y = math.max(y, p[2])
		end
	end
	return y
end

return {
	pieces_build = function()
		local pieces = {
			{ shape = "kicker", width = 6, length = 10, height = 3 },
			{ shape = "loop", width = 6, radius = 8 },
			{ shape = "corkscrew", width = 6, length = 40, radius = 5, turns = 1 },
			{ shape = "half_pipe", length = 20, radius = 4, flat = 6 },
		}
		for i, piece in pieces do
			map.put({ id = `s{i - 1}`, name = "Stunt", kind = { type = "stunt", piece = piece } })
		end
		for i = 0, 3 do
			assert(#generated.meshes({ entity = `s{i}` }) > 0, `s{i} draws nothing`)
		end
		local y = top(generated.meshes({ entity = "s1" }))
		assert(math.abs(y - 16.3) < 0.5, `loop top at {y}`)
	end,

	kinds_are_checked_and_filled_in = function()
		local good = { type = "stunt", piece = { shape = "corkscrew", width = 6, length = 40, radius = 5, turns = -1 } }
		local err = plugin.check(good)
		assert(err == nil, `a good stunt refused: {err}`)
		local bad = {
			{ type = "stunt", piece = { shape = "loop", width = 6, radius = 0.1 } },
			{ type = "stunt", piece = { shape = "corkscrew", width = 6, length = 40, radius = 5, turns = 0.1 } },
			{ type = "stunt", piece = { shape = "kicker", width = 6 } },
			{ type = "stunt", piece = { shape = "ramp", width = 6 } },
		}
		for i, kind in bad do
			assert(plugin.check(kind) ~= nil, `bad stunt {i} accepted`)
		end
		map.put({ id = "s", kind = { type = "stunt", piece = { shape = "loop", width = 6, radius = 8 } } })
		local piece = map.get("s").kind.piece
		assert(piece.material == "#c8553d", `material {piece.material}`)
		assert(piece.shift == nil, "a shift was filled in")
	end,

	the_race_road_preset_is_this_plugins_data = function()
		local race = plugin.data("roads.json").race
		assert(race, "no race preset in roads.json")
		assert(race.lanes_forward == 2 and race.lanes_back == 0, "a one-way track")
		assert(race.markings == false and race.sidewalk == 0, "no markings or sidewalk")
		assert(race.bank == 12 and #race.layers == 4, "banked, with kerb stripes")
	end,
}
