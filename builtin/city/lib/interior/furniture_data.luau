-- Placeholder furniture by room size.
-- The set with the largest min_area (m2) that a room reaches is used. size is
-- {along the wall, out from it, height}; wall is front, back, left or right;
-- along is start, middle or end of that wall. Sorted by min_area.
return {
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
