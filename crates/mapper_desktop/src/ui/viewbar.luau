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

return function(ctx: UiCtx): Made
  local v = ctx.viewbar
  return {
    ui.button { label = v.mode, menu = true, tip = "Mode", entries(v.modes) },
    ui.divider { vertical = true },
    ui.row {
      ui.button { icon = "magnet", label = "", tip = "Snap to grid", action = "editor:snap", on = v.snap },
      ui.button { icon = "chevron", label = "", tip = "Snap settings", menu = true, on = v.snap, entries(v.snaps) },
    },
    ui.divider { vertical = true },
    ui.button { icon = v.shading, label = "", tip = "Shading", variant = "chip", menu = true, entries(v.shadings) },
  }
end
