-- Road profiles: the defaults and the built-in presets (the fields that differ
-- from them); a plugin's `roads.json` data file adds presets.
--
--   local presets = require("road/presets")
--   presets.DEFAULT                  -- RoadProfile::default() as a table
--   presets.PRESETS[name]            -- the fields a preset changes
--   presets.profile(p)               -- a copy of p with left-out fields defaulted,
--                                       and copied
--   presets.preset(name)             -- a full profile for a preset, or nil
--   presets.width(p)                 -- curb to curb
--   presets.bus_width(p)             -- an added bus lane's width each side, or 0
local util = require("road/util")

local M = {}

M.DEFAULT = {
	lanes_forward = 1,
	lanes_back = 1,
	lane_width = 3.2,
	parking = 0,
	bike = 0,
	median = 0,
	sidewalk = 2.5,
	curb_height = 0.15,
	corner_radius = 5,
	round_back_corners = false,
	dressing = true,
	lamp_light = 8000,
	markings = true,
	turn_lane = 0,
	shoulder = 0,
	ruts = 0,
	grain = 0,
	wear = 0,
	weather = 0.4,
	traffic_marks = true,
	bank = 0,
	asphalt = "#3b3d40",
	paving = "#a9a79f",
	curb = "#8d8b85",
	white = "#e6e6de",
	yellow = "#d9a933",
	-- true: the outermost lane each way carries buses; a width: a bus lane
	-- that wide added each way.
	bus_lane = false,
	-- Grooved tram rails in the innermost lane each way.
	tram = false,
	-- Meters between speed humps; 0 for none.
	speed_bumps = 0,
	-- Pedestrian refuge islands in the crosswalks of wide roads with no median.
	refuge = true,
	-- A railway: its lanes are tracks, and roads meeting it cross on the level.
	rail = false,
	-- false: nothing drives here (footpaths, pedestrian streets); the lanes
	-- only give the paved width.
	traffic = true,
}
-- (`speed_limit`, km/h from 5 to 130, has no default: it is unset unless a
-- preset or profile gives one.)

M.PRESETS = {
	alley = {
		speed_limit = 20,
		corner_radius = 3.0,
		lane_width = 3.5,
		lanes_back = 0,
		markings = false,
		sidewalk = 0.0,
	},
	avenue = {
		speed_limit = 50,
		bike = 1.6,
		corner_radius = 8.0,
		lanes_back = 2,
		lanes_forward = 2,
		sidewalk = 3.5,
	},
	boulevard = {
		speed_limit = 50,
		corner_radius = 8.0,
		lanes_back = 2,
		lanes_forward = 2,
		median = 3.0,
		parking = 2.2,
		sidewalk = 4.5,
		turn_lane = 30.0,
	},
	footpath = {
		asphalt = "#a39b8e",
		corner_radius = 2.0,
		curb_height = 0.0,
		grain = 0.5,
		lane_width = 2.5,
		lanes_back = 0,
		markings = false,
		props = { lamp = { spacing = 50.0 } },
		sidewalk = 0.0,
		traffic = false,
		traffic_marks = false,
		weather = 0.3,
	},
	pedestrian = {
		asphalt = "#b3aa9b",
		corner_radius = 3.0,
		curb_height = 0.0,
		grain = 0.3,
		lane_width = 3.0,
		markings = false,
		sidewalk = 4.0,
		traffic = false,
		traffic_marks = false,
	},
	cobble = {
		asphalt = "#57524b",
		layers = {
			{
				color = "#8b857a",
				every_across = { 0.17, 0.155 },
				every_along = { 0.13, 0.12 },
				from = "center",
				height = 0.018,
				metallic = 0.0,
				opacity = 0.8,
				shape = "ellipse",
				slant = 0.35,
				wears = true,
			},
		},
		markings = false,
		traffic_marks = false,
	},
	dirt = {
		speed_limit = 40,
		asphalt = "#8a6a47",
		corner_radius = 4.0,
		curb = "#6e5439",
		curb_height = 0.0,
		grain = 0.8,
		lane_width = 3.0,
		markings = false,
		ruts = 0.8,
		shoulder = 1.4,
		sidewalk = 0.0,
	},
	highway = {
		speed_limit = 100,
		corner_radius = 15.0,
		lane_width = 3.7,
		lanes_back = 3,
		lanes_forward = 3,
		median = 2.0,
		sidewalk = 0.0,
	},
	race = {
		bank = 12.0,
		curb_height = 0.0,
		lane_width = 5.0,
		lanes_back = 0,
		lanes_forward = 2,
		layers = {
			{
				across = { 0.0, 0.9 },
				color = "#e8e8e0",
				from = "left",
				height = 0.03,
				metallic = 0.0,
				opacity = 1.0,
				shape = "rect",
				slant = 0.0,
				wears = true,
			},
			{
				across = { 0.0, 0.9 },
				color = "#b3261e",
				every_along = { 4.0, 2.0 },
				from = "left",
				height = 0.03,
				metallic = 0.0,
				opacity = 1.0,
				shape = "rect",
				slant = 0.0,
				wears = true,
			},
			{
				across = { 0.0, 0.9 },
				color = "#e8e8e0",
				from = "right",
				height = 0.03,
				metallic = 0.0,
				opacity = 1.0,
				shape = "rect",
				slant = 0.0,
				wears = true,
			},
			{
				across = { 0.0, 0.9 },
				color = "#b3261e",
				every_along = { 4.0, 2.0 },
				from = "right",
				height = 0.03,
				metallic = 0.0,
				opacity = 1.0,
				shape = "rect",
				slant = 0.0,
				wears = true,
			},
		},
		markings = false,
		sidewalk = 0.0,
	},
	rail = {
		asphalt = "#77716a",
		curb = "#68635c",
		curb_height = 0.0,
		grain = 1.0,
		lane_width = 3.4,
		lanes_back = 0,
		markings = false,
		rail = true,
		shoulder = 0.9,
		sidewalk = 0.0,
		sweeps = {
			{
				across = 0.0,
				bottom = 0.0,
				every = { 0.65, 0.25 },
				height = 0.11,
				material = "#4a3826",
				width = 2.6,
			},
			{
				across = -0.7175,
				bottom = 0.1,
				height = 0.26,
				material = "#8f8a86",
				width = 0.08,
			},
			{
				across = 0.7175,
				bottom = 0.1,
				height = 0.26,
				material = "#8f8a86",
				width = 0.08,
			},
		},
		traffic_marks = false,
	},
	street = {
		speed_limit = 30,
		parking = 2.2,
	},
	tram = {
		speed_limit = 50,
		corner_radius = 8.0,
		lane_width = 3.5,
		sidewalk = 3.5,
		tram = true,
	},
	track = {
		asphalt = "#8a6a47",
		corner_radius = 4.0,
		curb = "#6e5439",
		curb_height = 0.0,
		grain = 0.8,
		lane_width = 3.4,
		lanes_back = 0,
		markings = false,
		ruts = 0.8,
		shoulder = 1.4,
		sidewalk = 0.0,
	},
}

-- Lists that default to empty.
local LISTS = { "props", "layers", "sweeps" }

function M.profile(p)
	local full = {}
	for k, v in M.DEFAULT do
		full[k] = v
	end
	for _, k in LISTS do
		full[k] = {}
	end
	if p then
		for k, v in p do
			full[k] = v
		end
	end
	return util.copy(full)
end

function M.preset(name)
	-- Presets a project's plugins add (their `roads.json`) come first.
	local fields = (plugin and plugin.data("roads.json")[name]) or M.PRESETS[name]
	if not fields then
		return nil
	end
	return M.profile(fields)
end

function M.bus_width(p)
	local bus = p.bus_lane
	return if type(bus) == "number" and bus > 0 then bus else 0
end

function M.width(p)
	local lanes = (p.lanes_forward + p.lanes_back) * p.lane_width
	return (p.median + lanes) + (2 * (p.parking + p.bike + M.bus_width(p)))
end

return M
