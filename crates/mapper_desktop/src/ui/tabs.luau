-- The sidebar's tabs, a column along its panel's left edge: icons named on
-- hover. Scene, Assets and World, then after a rule a tab per plugin with world sections
-- (`ctx.tabs.plugins`). A tab sends `editor:tab:<scene | assets | world>`
-- or `editor:tab:plugin:<id>`.

local function tab(open: string, name: string, icon: string, label: string): Element
  return ui.button { icon = icon, label = "", tip = label, on = open == name, action = "editor:tab:" .. name }
end

return function(ctx: UiCtx): Made
  local open = ctx.tabs.tab
  local tabs = {
    tab(open, "scene", "layers", "Scene"),
    tab(open, "assets", "folder_open", "Assets"),
    tab(open, "world", "sun", "World"),
  }
  if #ctx.tabs.plugins > 0 then
    table.insert(tabs, ui.divider {})
    for _, p in ctx.tabs.plugins do
      table.insert(tabs, tab(open, "plugin:" .. p.id, p.icon, p.name))
    end
  end
  return { ui.column(tabs) }
end
