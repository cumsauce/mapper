-- The tool strips at the viewport's left edge: the object tools, then the
-- chosen tool's options (brush shapes; what the entity tool places).
-- Values come from `ctx.tools` (crates/mapper_desktop/src/tools_ui.rs).

-- A menu of choices: a button that opens them below it.
local function choices(icon: string, label: string, on: boolean, list): Element
  local out = {}
  for _, e in list do
    table.insert(out, ui.button {
      label = e.label, action = e.action, icon = e.icon, variant = "menu", checked = e.on,
    })
  end
  return ui.button { icon = icon, label = "", tip = label, menu = true, on = on, out }
end

return function(ctx: UiCtx): Made
  local t = ctx.tools
  local out: { Element } = {}
  if t.object then
    local tools = {}
    for _, tool in t.tools do
      table.insert(tools, ui.tool { icon = tool.icon, label = tool.label, action = tool.action, on = tool.on })
    end
    table.insert(out, ui.strip(tools))
  end
  if t.tool == "brush" then
    local shapes = {}
    for _, s in t.shapes do
      if s.ready then
        table.insert(shapes, ui.button {
          label = s.label, icon = s.icon, action = s.action, variant = "menu", checked = s.on,
        })
      else
        table.insert(shapes, ui.label { text = s.label .. " (soon)", icon = s.icon, tone = "dim" })
      end
    end
    table.insert(out, ui.strip { label = "Shape", ui.button { icon = "cube", label = "", tip = "Shape", menu = true, on = true, shapes } })
  elseif t.tool == "entity" then
    local strip = {
      ui.tool { icon = "diamond", label = "Entity", action = "editor:entity_choice:entity", on = t.entity },
      choices(t.light_icon, "Light", t.light, t.lights),
    }
    if #t.templates > 0 then
      table.insert(strip, choices("part", "Type", t.template, t.templates))
    end
    table.insert(out, ui.strip(strip))
  end
  return out
end
