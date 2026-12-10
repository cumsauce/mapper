-- Placeholder furniture by room use, and by size for rooms without one.
-- A room with a use takes that set; otherwise the set with the largest
-- min_area (m2) that it reaches. size is {along the wall, out from it,
-- height}; wall is front, back, left or right; along is start, middle or end
-- of that wall; inset is how far from the wall's ends (default 0.1). Sets by
-- size are sorted by min_area. Items that do not fit are left out.
return {
	uses = {
		bedroom = {
			items = {
				{ name = "bed", size = { 2, 1.6, 0.55 }, wall = "back", along = "start" },
				{ name = "nightstand", size = { 0.5, 0.4, 0.5 }, wall = "back", along = "start", inset = 2.2 },
				{ name = "wardrobe", size = { 1.2, 0.6, 2 }, wall = "right", along = "end" },
				{ name = "chest", size = { 0.9, 0.5, 0.8 }, wall = "left", along = "middle" },
			},
		},
		kitchen = {
			items = {
				{ name = "counter", size = { 2.4, 0.6, 0.9 }, wall = "back", along = "start" },
				{ name = "cupboard", size = { 1, 0.6, 2 }, wall = "back", along = "end" },
				{ name = "table", size = { 1.2, 0.8, 0.75 }, wall = "left", along = "middle" },
			},
		},
		living = {
			items = {
				{ name = "sofa", size = { 2, 0.9, 0.8 }, wall = "back", along = "middle" },
				{ name = "low table", size = { 1, 0.6, 0.45 }, wall = "left", along = "middle" },
				{ name = "shelf", size = { 1.6, 0.4, 1.8 }, wall = "right", along = "middle" },
			},
		},
		office = {
			items = {
				{ name = "desk", size = { 1.4, 0.7, 0.75 }, wall = "back", along = "start" },
				{ name = "desk", size = { 1.4, 0.7, 0.75 }, wall = "back", along = "end" },
				{ name = "desk", size = { 1.4, 0.7, 0.75 }, wall = "left", along = "middle" },
				{ name = "cabinet", size = { 0.8, 0.5, 1.2 }, wall = "right", along = "middle" },
			},
		},
		bathroom = {
			items = {
				{ name = "bath", size = { 1.7, 0.75, 0.6 }, wall = "back", along = "start" },
				{ name = "basin", size = { 0.6, 0.45, 0.85 }, wall = "right", along = "middle" },
			},
		},
		shop = {
			items = {
				{ name = "shelf", size = { 2, 0.5, 1.8 }, wall = "back", along = "start" },
				{ name = "shelf", size = { 2, 0.5, 1.8 }, wall = "back", along = "end" },
				{ name = "shelf", size = { 2, 0.5, 1.8 }, wall = "left", along = "middle" },
				{ name = "shelf", size = { 2, 0.5, 1.8 }, wall = "right", along = "middle" },
				{ name = "counter", size = { 1.8, 0.6, 1 }, wall = "front", along = "end", inset = 0.8 },
			},
		},
		storage = {
			items = {
				{ name = "rack", size = { 2, 0.6, 2 }, wall = "back", along = "start" },
				{ name = "rack", size = { 1.5, 0.6, 2 }, wall = "left", along = "middle" },
				{ name = "crate", size = { 0.8, 0.6, 0.7 }, wall = "right", along = "end" },
			},
		},
	},
	rooms = {
		{
			min_area = 4,
			items = {
				{ name = "crate", size = { 0.8, 0.6, 0.7 }, wall = "back", along = "end" },
			},
		},
		{
			min_area = 9,
			items = {
				{ name = "bed", size = { 2, 1.4, 0.55 }, wall = "back", along = "start" },
				{ name = "table", size = { 1.2, 0.7, 0.75 }, wall = "back", along = "end" },
				{ name = "shelf", size = { 1.4, 0.4, 1.8 }, wall = "right", along = "middle" },
			},
		},
		{
			min_area = 20,
			items = {
				{ name = "bed", size = { 2, 1.5, 0.55 }, wall = "back", along = "start" },
				{ name = "counter", size = { 2.4, 0.6, 0.9 }, wall = "back", along = "end" },
				{ name = "table", size = { 1.6, 0.9, 0.75 }, wall = "left", along = "middle" },
				{ name = "shelf", size = { 2, 0.4, 1.8 }, wall = "right", along = "middle" },
				{ name = "sofa", size = { 1.8, 0.8, 0.8 }, wall = "front", along = "start", inset = 0.8 },
			},
		},
	},
}
