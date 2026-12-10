-- The bar over the viewport: the editing mode, snapping and shading. Each
-- is a tool whose flyout, under it (the bar is a row), holds its choices.
-- Values come from `ctx.viewbar` (crates/mapper_desktop/src/tools_ui.rs),
-- redrawn in place when they change; the bar's frame is drawn by Rust.

-- A menu's entries, with an icon and a check by the chosen one.
local function entries(list): { Element }
  local out = {}
  for _, e in list do
    table.insert(out, ui.button {
      label = e.label, action = e.action, icon = e.icon, variant = "menu", checked = e.on,
    })
  end
  return out
end

-- A tool of the bar named `name`, with `choices` in its flyout while open.
-- With no icon it shows its label.
local function tool(v, name: string, icon: string, label: string, on: boolean, title: string, choices): Element
  local flyout = {}
  if v.flyout == name then
    flyout = { ui.popover { title = title, choices } }
  end
  return ui.tool {
    icon = icon, label = label, action = "editor:flyout:" .. name, on = on, menu = true, below = true,
    flyout,
  }
end

return function(ctx: UiCtx): Made
  local v = ctx.viewbar
  -- Snapping turns on and off in its own flyout, above what it snaps to.
  local snaps = {
    ui.button { label = "Snap", action = "editor:snap", variant = "menu", icon = "magnet", checked = v.snap },
  }
  for _, e in entries(v.snaps) do
    table.insert(snaps, e)
  end
  return {
    tool(v, "mode", "", v.mode, false, "Mode", entries(v.modes)),
    ui.divider { vertical = true },
    tool(v, "snap", "magnet", "Snap", v.snap, "Snap to", snaps),
    ui.divider { vertical = true },
    tool(v, "shading", v.shading, "Shading", false, "Shading", entries(v.shadings)),
  }
end
