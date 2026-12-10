-- The Assets tab: search the project's model files, and place one.
return function(ctx: UiCtx): Made
  local a = ctx.assets
  if not a.saved then
    return ui.note { text = "Save the map to list its project's assets." }
  end
  local files = {}
  for _, file in a.files do
    table.insert(files, ui.button { label = file, action = "editor:place:" .. file })
  end
  return {
    ui.text { label = "Search project assets", bind = "assets.search", value = a.search, commit = "enter" },
    files,
    #files == 0 and ui.note { text = "No models match." },
    ui.divider {},
    ui.button { label = "Import linked asset…", action = "editor:import" },
  }
end
