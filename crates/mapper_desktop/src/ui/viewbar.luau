-- The bar over the viewport: the editing mode, snapping and shading, each
-- a menu. Values come from `ctx.viewbar`
-- (crates/mapper_desktop/src/tools_ui.rs), redrawn in place when they
-- change; the bar's frame is drawn by Rust.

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

-- Snapping: a tool lit while snapping is on, whose flyout (under it, as
-- the bar is a row) turns it on and off and picks what it snaps to.
local function snap(v): Element
  local flyout = {}
  if v.flyout == "snap" then
    local choices = {
      ui.button { label = "Snap", action = "editor:snap", variant = "menu", icon = "magnet", checked = v.snap },
    }
    for _, e in entries(v.snaps) do
      table.insert(choices, e)
    end
    flyout = { ui.popover { title = "Snap to", choices } }
  end
  return ui.tool {
    icon = "magnet", label = "Snap", action = "editor:flyout:snap", on = v.snap, menu = true, below = true,
    flyout,
  }
end

return function(ctx: UiCtx): Made
  local v = ctx.viewbar
  return {
    ui.button { label = v.mode, menu = true, tip = "Mode", entries(v.modes) },
    ui.divider { vertical = true },
    snap(v),
    ui.divider { vertical = true },
    ui.button { icon = v.shading, label = "", tip = "Shading", variant = "chip", menu = true, entries(v.shadings) },
  }
end
