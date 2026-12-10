-- Where the houses tools appear in the editor. Each function returns
-- described UI (`ui.*`); the editor calls it when it redraws. Actions are
-- `run:<tool>`, `open:<tool>` (a flyout), `pick:<tool>` (a mode's tool);
-- binds are `<tool>.<param>` (a setting) or `entity.<path>` (the selection).
-- Types: types/ui.d.luau (`UiScript`, `UiCtx`, the element props).

local function button(tool, ctx, action)
  return ui.tool{ icon = ctx.icons[tool.id], label = tool.name,
    action = (action or "run:") .. tool.id, on = ctx.active == tool.id }
end

local terrace = { id = "terrace", name = "Terrace" }
local detached = { id = "detached", name = "Detached house" }

local places: UiScript = {
  modes = { { id = "build", name = "Build houses" } },

  toolbar = function(ctx)
    if ctx.mode == "build" then
      local active = ctx.active and (ctx.active == "terrace" and "Terrace" or "Detached house")
      return {
        ui.strip{ label = "Build houses",
          button(terrace, ctx, "pick:"), button(detached, ctx, "pick:") },
        active and ui.hint{ text = active .. ": click where it goes" } or nil,
      }
    end
    local open = ctx.open == "terrace"
    return {
      ui.strip{
        ui.tool{ icon = ctx.icons.terrace, label = "Terrace", action = "open:terrace",
          on = open, menu = true,
          open and ui.popover{ title = "Terrace", icon = ctx.icons.terrace,
            ui.button{ label = "Detached house", action = "run:detached", variant = "menu" },
            ctx.setting("terrace.count"),
            ctx.setting("terrace.width"),
            ui.button{ label = "Run", action = "run:terrace" } } },
      },
      ui.strip{ label = "Houses", button(terrace, ctx), button(detached, ctx) },
    }
  end,

  inspector = function(entity, ctx)
    if entity.kind.type ~= "building" then
      return nil
    end
    local facade = entity.kind.facade or {}
    return ui.section{ title = "Houses",
      ui.number{ label = "Floors (this house)", bind = "entity.facade.floors",
        value = facade.floors or 1, min = 1, max = 6, commit = "enter" },
      ui.choice{ label = "Roof (this house)", bind = "entity.facade.roof_shape",
        value = facade.roof_shape or "gable", options = { "gable", "hip", "mansard" } },
      ctx.setting("detached.width"),
      ctx.setting("detached.depth"),
      ctx.setting("detached.floors"),
      ctx.setting("detached.roof"),
      ctx.setting("detached.inside"),
      ui.button{ label = "Detached house", action = "run:detached" },
    }
  end,

  menus = {
    file = function(ctx)
      return { ui.button{ label = "Add a terrace…", action = "run:terrace" } }
    end,
    view = function(ctx)
      return { ui.button{ label = "Add a detached house", action = "run:detached" } }
    end,
  },
}

return places
