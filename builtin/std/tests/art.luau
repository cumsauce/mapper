-- The generic models load from their .glb files and keep their size.
local art = require("art")

return {
	every_model_loads = function()
		for _, name in art.NAMES do
			local size = art.size(name)
			assert(size[1] > 0.01 and size[2] > 0.01 and size[3] > 0.01, `{name} is {size[1]} x {size[2]} x {size[3]}`)
			local m = assets.mesh(`@std/art/{name}.glb`)
			assert(#m.parts > 0, `{name} has no parts`)
			for _, part in m.parts do
				assert(#part.points % 9 == 0, `{name}: points are not whole triangles`)
				assert(string.match(part.color, "^#%x%x%x%x%x%x$"), `{name}: colour {part.color}`)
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
