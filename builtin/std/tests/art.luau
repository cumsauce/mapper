-- The generic models are boxes: each has a size, valid colours, and no two
-- of its boxes overlap or share an outward plane (the city's z-fight audit).
local art = require("art")
local models = require("art_models")

local EPS = 0.002

-- Overlap of two intervals' length.
local function span(a0, a1, b0, b1)
	return math.min(a1, b1) - math.max(a0, b0)
end

return {
	every_model_has_a_size = function()
		for _, name in art.NAMES do
			assert(models[name] ~= nil and #models[name] > 0, `{name} has no boxes`)
			local size = art.size(name)
			assert(size[1] > 0.01 and size[2] > 0.01 and size[3] > 0.01, `{name} is {size[1]} x {size[2]} x {size[3]}`)
			for _, b in models[name] do
				assert(string.match(b[1], "^#%x%x%x%x%x%x$"), `{name}: colour {b[1]}`)
				for i = 1, 3 do
					assert(b[3][i] > b[2][i], `{name}: empty box`)
				end
			end
		end
	end,

	boxes_neither_overlap_nor_share_a_plane = function()
		for _, name in art.NAMES do
			local list = models[name]
			for i = 1, #list do
				for j = i + 1, #list do
					local a, b = list[i], list[j]
					local volume = 1
					for k = 1, 3 do
						volume *= math.max(0, span(a[2][k], a[3][k], b[2][k], b[3][k]))
					end
					assert(volume < 1e-9, `{name}: boxes {i} and {j} overlap`)
					for axis = 1, 3 do
						-- Same-facing faces (both minimums, or both maximums).
						for side = 2, 3 do
							if math.abs(a[side][axis] - b[side][axis]) < EPS then
								local area = 1
								for k = 1, 3 do
									if k ~= axis then
										area *= math.max(0, span(a[2][k], a[3][k], b[2][k], b[3][k]))
									end
								end
								assert(area < 1e-9, `{name}: boxes {i} and {j} coincide on axis {axis}`)
							end
						end
					end
				end
			end
		end
	end,

	a_mailbox_is_mailbox_sized = function()
		local size = art.size("mailbox")
		assert(math.abs(size[2] - 1.315) < 0.01, `mailbox height {size[2]}`)
	end,

	vec_and_spacing_load = function()
		local vec = require("vec")
		local spacing = require("spacing")
		assert(vec ~= nil and spacing ~= nil)
		assert(require("@std/vec").add ~= nil, "@std/vec reaches the same file")
	end,
}
