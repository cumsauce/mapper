-- Small helpers the nature ops share.
--
--   local ops = require("ops")
--   ops.fail(text)     stops the op with `text` (no position)
--   ops.flat(p)        {x, y, z} -> {x, z}
--   ops.list(t)        t, or nil when empty (Luau cannot tell [] from {})
local M = {}

function M.fail(text)
	error(text, 0)
end

function M.flat(p)
	return { p[1], p[3] }
end

function M.list(t)
	if t == nil or next(t) == nil then
		return nil
	end
	return t
end

return M
