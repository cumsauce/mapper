-- After a `delete`: when a group went that had its own streets ending on a
-- road outside it (a suburb's cul-de-sacs, `<group>-cul-N`), rejoin that road
-- at the junctions they leave, as `lot/clear` does when a fill is redone.
-- The junctions come from the deleted roads' ends; those still on the map
-- are rejoined.
local clear = require("lot/clear")

return function(deleted, group)
	if group == nil then
		return nil
	end
	clear.rejoin(clear.ends(group, deleted))
	return nil
end
