-- The Settings dialog: this project's name and which plugins it uses, and the
-- plugins installed for this user. Rust gives the data as `ctx.settings`
-- (crates/mapper_desktop/src/settings.rs) and stages every edit; the name
-- goes to the `settings.name` bind, buttons to `editor:settings:*` actions.

local function act(step: string, id: string?): string
  if id then
    return "editor:settings:" .. step .. ":" .. id
  end
  return "editor:settings:" .. step
end

local function project(s): Children
  if not s.saved then
    return { ui.label { text = "Save the map to give it a project." } }
  end
  return {
    ui.text { label = "Name", bind = "settings.name", value = s.name, commit = "typing" },
    ui.label {
      text = string.format(
        "Saved in %s in %s and shared by every map there. More project settings will appear here.",
        s.project.file,
        s.project.folder
      ),
    },
  }
end

local function rows(s): { Element }
  local out = {}
  for _, p in s.plugins do
    table.insert(out, ui.item {
      key = p.id,
      label = p.name,
      action = act("select", p.id),
      selected = p.selected,
      meta = p.meta,
      icon = p.icon or "part",
      check = if p.checkable then p.checked else nil,
      check_action = if p.checkable then act("check", p.id) else nil,
    })
  end
  return out
end

local function details(p): Children
  local out: { Element } = {
    ui.label { text = string.upper(p.name), size = "small", icon = p.icon or "part", icon_size = 32 },
  }
  if p.about ~= "" then
    table.insert(out, ui.label { text = p.about, tone = "fg" })
  end
  table.insert(out, ui.label { text = "Tools: " .. table.concat(p.tools, ", ") })
  return out
end

local function plugins(s): Children
  local out: { Element } = {
    ui.label {
      text = if s.saved
        then "Installed for you and available in every project. Tick the ones to use in this one."
        else "Installed for you. Save the map to choose which ones this project uses.",
    },
    ui.list {
      empty = "No plugins installed. Use + to install one from a folder, or More for a zip.",
      add = act("add"),
      remove = if s.can_remove then act("remove") else nil,
      rows(s),
    },
  }
  if s.removed then
    table.insert(out, ui.row {
      ui.label { text = "Removed " .. s.removed.id .. "." },
      ui.spacer {},
      ui.button { label = "Undo", action = act("undo") },
    })
  end
  if s.selected then
    for _, e in details(s.selected) :: { Element } do
      table.insert(out, e)
    end
  end
  for _, problem in s.problems do
    table.insert(out, ui.label { text = problem, tone = "bad", size = "small" })
  end
  return out
end

return function(ctx: UiCtx): Made
  local s = ctx.settings
  local on_plugins = s.page == "plugins"
  return ui.dialog {
    title = "Settings",
    close = act("close"),
    pages = {
      { label = "Project", action = act("page", "project"), on = not on_plugins },
      { label = "Plugins", action = act("page", "plugins"), on = on_plugins },
    },
    primary = { label = "Done", action = act("done") },
    secondary = if on_plugins
      then {
        { label = "Install from zip…", action = act("add_zip") },
        { label = "Reload plugins", action = act("reload") },
        { label = "Open plugins folder", action = act("reveal") },
      }
      else {},
    ask = if s.asking == "discard"
      then {
        text = "You have unsaved changes.",
        cancel = { label = "Keep editing", action = act("keep") },
        confirm = { label = "Discard", action = act("confirm") },
      }
      else nil,
    if on_plugins then plugins(s) else project(s),
  }
end
