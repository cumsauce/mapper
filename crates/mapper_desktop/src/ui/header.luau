-- The title bar: the app's name, its menus and the project's title on the
-- left; the people on the map on the right. Values come from `ctx.header`
-- (crates/mapper_desktop/src/header_ui.rs), which Rust redraws in place when
-- they change. The bar keeps the two rows apart and lets the window be
-- dragged by the space between them; the app icon is drawn by Rust.

-- A dropdown of the bar: its entries are menu buttons, with their key and a
-- check by the settings that are on.
local function menu(m): Element
  local items = {}
  for _, item in m.items do
    table.insert(items, ui.button {
      label = item.label, action = item.action, variant = "menu",
      shortcut = item.shortcut, checked = item.on,
    })
  end
  return ui.button { label = m.label, menu = true, items }
end

-- The app's name, menus, and where the map lives: project › title / file.
local function left(h): Element
  local row: { Element } = { ui.label { text = "Mapper", size = "title", tone = "fg" } }
  for _, m in h.menus do
    table.insert(row, menu(m))
  end
  if h.project then
    table.insert(row, ui.label { text = h.project .. " ›", tone = "dim" })
  end
  table.insert(row, ui.label { text = h.title, tone = "fg", wrap = false })
  if h.file then
    table.insert(row, ui.label { text = "/ " .. h.file, tone = "dim", wrap = false })
  end
  return ui.row { row }
end

-- An avatar per person (their initials in their colour; pressed to follow
-- them), and a button for the rest when there are more than fit.
local function people(h): Element
  local row: { Element } = {}
  if h.presence then
    for _, p in h.participants do
      table.insert(row, ui.avatar {
        initials = p.initials, seed = p.seed, action = p.action, on = p.following,
        label = "Follow " .. p.name,
      })
    end
    if h.more > 0 then
      table.insert(row, ui.button {
        label = "+" .. tostring(h.more), action = "editor:more_participants", on = h.show_all,
      })
    end
  end
  return ui.row { row }
end

return function(ctx: UiCtx): Made
  local h = ctx.header
  return { left(h), people(h) }
end
