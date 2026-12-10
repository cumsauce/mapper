-- The Scene tab: the map's groups and objects as an outline. Rust gives the
-- data as `ctx.scene` (crates/mapper_desktop/src/scene_ui.rs); rows send
-- `editor:select:`, `select_group:`, `fold:` and `visible:` actions, and a
-- row dragged onto a group (or the space around the rows) moves it there.

-- An object's row and, indented under it, its cuts while it is open.
local function branch(o, depth: number, out: { Element })
  local cuts = #o.cuts > 0
  table.insert(out, ui.item {
    key = "e:" .. o.id,
    label = o.name,
    action = "editor:select:" .. o.id,
    selected = o.selected,
    icon = "part",
    depth = depth,
    fold = if cuts then o.open else nil,
    fold_action = if cuts then "editor:fold:e:" .. o.id else nil,
    faint = o.hidden,
    -- The guide ties a member to its folder.
    guide = o.group ~= nil,
    end_icon = if o.hidden then "hide" else "eye",
    end_label = (if o.hidden then "Show " else "Hide ") .. o.name,
    end_action = "editor:visible:" .. o.id,
    drag = o.id,
    -- Dropped on a row, a row joins that row's group.
    drop = "group:" .. (o.group or ""),
    tree = true,
  })
  if cuts and o.open then
    for _, cut in o.cuts do
      branch(cut, depth + 1, out)
    end
  end
end

return function(ctx: UiCtx): Made
  local s = ctx.scene
  local rows = {}
  for _, g in s.groups do
    table.insert(rows, ui.item {
      key = "g:" .. g.name,
      label = g.name,
      action = "editor:select_group:" .. g.name,
      selected = g.selected,
      icon = "folder_open",
      depth = 0,
      fold = g.open,
      fold_action = "editor:fold:g:" .. g.name,
      drop = "group:" .. g.name,
      tree = true,
    })
    if g.open then
      for _, o in g.objects do
        branch(o, 1, rows)
      end
    end
  end
  for _, o in s.objects do
    branch(o, 0, rows)
  end
  -- The space around the rows ungroups.
  return ui.list { empty = "No objects", drop = "group:", frame = false, rows }
end
