-- The merged JSON data files of the plugins in use (`plugin.data`), or an
-- empty table where a run cannot read them. Nature learns everything it
-- knows of other plugins' kinds this way: keep_clear.json, stand_on.json,
-- water.json and mixes.json (docs/nature.md).
--
--   local data = require("data")
--   data(name) -> {[string]: any}
return function(name: string): { [string]: any }
	local p = plugin
	if p and p.data then
		return p.data(name) or {}
	end
	return {}
end
