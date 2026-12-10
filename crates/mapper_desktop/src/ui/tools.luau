-- The tool row at the viewport's top left (`tools`: the object tools) and
-- the row under it (`options`: the chosen tool's options, brush shapes or
-- what the entity tool places). Plugins' strips join these rows. Values
-- come from `ctx.tools` / `ctx.options` (crates/mapper_desktop/src/tools_ui.rs).

-- A tool that opens its choices in a flyout under it while `name` is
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

local function tools(ctx: UiCtx): Made
  local t = ctx.tools
  local out = {}
  for _, tool in t.tools do
    table.insert(out, ui.tool { icon = tool.icon, label = tool.label, action = tool.action, on = tool.on })
  end
  return { ui.strip(out) }
end

local function options(ctx: UiCtx): Made
  local t = ctx.options
  if t.tool == "brush" then
    return { ui.strip { label = "Shape", choices(t, "shape", "cube", "Shape", true, t.shapes) } }
  elseif t.tool == "entity" then
    local strip = {
      ui.tool { icon = "diamond", label = "Entity", action = "editor:entity_choice:entity", on = t.entity },
      choices(t, "light", t.light_icon, "Light", t.light, t.lights),
    }
    if #t.templates > 0 then
      table.insert(strip, choices(t, "type", "part", "Type", t.template, t.templates))
    end
    return { ui.strip(strip) }
  end
  return {}
end

return { tools = tools, options = options }
