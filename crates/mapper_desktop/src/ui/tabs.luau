-- The sidebar's tab row. `ctx.tabs` names the open tab; a tab sends
-- `editor:tab:<scene | assets | world>`.

return function(ctx: UiCtx): Made
  local open = ctx.tabs.tab
  local tabs = {}
  for _, t in { { "Scene", "scene" }, { "Assets", "assets" }, { "World", "world" } } do
    table.insert(tabs, ui.button { label = t[1], action = "editor:tab:" .. t[2], variant = "tab", on = open == t[2] })
  end
  return { ui.row(tabs) }
end
