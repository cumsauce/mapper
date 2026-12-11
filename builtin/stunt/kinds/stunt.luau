-- Checks what the stunt schema cannot say: a corkscrew turns at least a
-- quarter either way.
return function(data, kind)
	local piece = data.piece
	if piece.shape == "corkscrew" and math.abs(piece.turns) < 0.25 then
		return "a corkscrew turns 0.25 to 8 times either way"
	end
	return nil
end
