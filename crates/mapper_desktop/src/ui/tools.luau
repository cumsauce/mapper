-- The tool strips at the viewport's left edge: the object tools, then the
-- chosen tool's options (brush shapes; what the entity tool places).
-- Values come from `ctx.tools` (crates/mapper_desktop/src/tools_ui.rs).

-- A tool that opens its choices in a flyout to its right while `name` is
-- the open flyout; lit while one of them is the one in use.
local function choices(t, name: string, icon: string, label: string, on: boolean, list): Element
  local flyout = {}
  if t.flyout == name then
    local out = {}
    for _, e in list do
      if e.ready == false then
        table.insert(out, ui.label { text = e.label .. " (soon)", icon = e.icon, tone = "dim" })
      else
        table.insert(out, ui.button {
          label = e.label, action = e.action, icon = e.icon, variant = "menu", checked = e.on,
        })
      end
    end
    flyout = { ui.popover { title = label, out } }
  end
  return ui.tool {
    icon = icon, label = label, action = "editor:flyout:" .. name, on = on, menu = true, flyout,
  }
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
    table.insert(out, ui.strip { label = "Shape", choices(t, "shape", "cube", "Shape", true, t.shapes) })
  elseif t.tool == "entity" then
    local strip = {
      ui.tool { icon = "diamond", label = "Entity", action = "editor:entity_choice:entity", on = t.entity },
      choices(t, "light", t.light_icon, "Light", t.light, t.lights),
    }
    if #t.templates > 0 then
      table.insert(strip, choices(t, "type", "part", "Type", t.template, t.templates))
    end
    table.insert(out, ui.strip(strip))
  end
  return out
end
