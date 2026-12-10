-- The editor's own panels, described with the same elements plugins use
-- (types/ui.d.luau). Each panel is a module beside this one.
local places: UiScript = {
  world = require("world"),
  inspector = require("inspector"),
  assets = require("assets"),
  scene = require("scene"),
  settings = require("settings"),
  header = require("header"),
  footer = require("footer"),
  viewbar = require("viewbar"),
  tools = require("tools").tools,
  options = require("tools").options,
  people = require("people"),
  tabs = require("tabs"),
}

return places
