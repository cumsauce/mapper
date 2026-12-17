-- The Inspector: what is selected and every group it has. Rust gives the
-- data as `ctx.inspector` (src/desktop/editor_ui.rs); edits go to
-- `selected.<path>`, `component.`, `skin.`, `cut_target.` and `run.` binds,
-- and buttons to `editor:` actions.

local DEGREES = 180 / math.pi

local function ruled(sections: { Element? }): { Element }
  local out = {}
  for _, section in sections do
    if section then
      if #out > 0 then
        table.insert(out, ui.divider {})
      end
      table.insert(out, section)
    end
  end
  return out
end

local function model(m): Element?
  if not m.model then
    return nil
  end
  return ui.row {
    ui.note { text = "Model" },
    ui.button { label = m.model.name or "Choose…", action = "editor:assign_model" },
  }
end

local function components(m): { Element }
  local out = {}
  for _, c in m.components do
    local fields = {}
    for _, f in c.fields do
      local bind = "component." .. c.name .. "." .. f.field
      local label = f.label .. " · " .. f.type
      if f.type == "bool" then
        table.insert(fields, ui.toggle { label = label, bind = bind, value = f.value })
      else
        table.insert(fields, ui.text { label = label, bind = bind, value = f.value, commit = "enter" })
      end
    end
    table.insert(out, ui.section { title = c.name, fields })
  end
  return out
end

local function properties(m): Element
  local e = m.entity
  local t = e.transform
  local kind = e.kind
  local extra = {}
  if kind.type == "brush" then
    extra = {
      ui.vector { label = "Dimensions", bind = "selected.kind.size", value = kind.size, min = 0.001, commit = "enter" },
      ui.choice {
        label = "Operation", bind = "selected.kind.operation", value = kind.operation,
        options = { "add", "subtract" }, labels = { "Add", "Cut" },
      },
    }
  elseif kind.type == "light" then
    local unit = if kind.light_type == "directional" then "lx" else "lm"
    extra = {
      ui.number { label = "Intensity", unit = unit, bind = "selected.kind.intensity", value = kind.intensity, min = 0, commit = "enter" },
      ui.color { label = "Color", bind = "selected.kind.color", value = kind.color },
      kind.light_type ~= "directional"
        and ui.number { label = "Range (m)", bind = "selected.kind.range", value = kind.range, min = 0, commit = "enter" },
    }
  end
  return ui.section {
    title = "Properties",
    ui.text { label = "Name", bind = "selected.name", value = e.name, commit = "enter" },
    ui.vector { label = "Position", bind = "selected.transform.translation", value = t.translation, commit = "enter" },
    ui.vector {
      label = "Rotation (°)", bind = "selected.transform.rotation", value = t.rotation,
      factor = DEGREES, commit = "enter",
    },
    ui.vector { label = "Scale", bind = "selected.transform.scale", value = t.scale, min = 0.001, commit = "enter" },
    extra,
    model(m),
  }
end

-- A plugin kind's own fields, from its schema (src/kind_fields.rs).
local function kind_field(f): Element?
  local bind = "selected." .. f.path
  if f.type == "number" then
    return ui.number { label = f.label, bind = bind, value = f.value, min = f.min, max = f.max, commit = "enter" }
  elseif f.type == "toggle" then
    return ui.toggle { label = f.label, bind = bind, value = f.value }
  elseif f.type == "choice" then
    return ui.choice { label = f.label, bind = bind, value = f.value, options = f.options }
  elseif f.type == "text" then
    return ui.text { label = f.label, bind = bind, value = f.value, commit = "enter" }
  elseif f.type == "vector" then
    return ui.vector { label = f.label, bind = bind, value = f.value, min = f.min, max = f.max, commit = "enter" }
  elseif f.type == "count" then
    return ui.row { ui.note { text = f.label }, ui.spacer {}, ui.note { text = f.value } }
  end
  return nil
end

local function kind(m): Element?
  local k = m.kind
  if not k then
    return nil
  end
  local rows = {}
  for _, f in k.fields do
    if f.type == "group" then
      local inner = {}
      for _, g in f.fields do
        local field = kind_field(g)
        if field then
          table.insert(inner, field)
        end
      end
      table.insert(rows, ui.column { ui.label { text = f.label, size = "small", tone = "dim" }, inner })
    else
      local field = kind_field(f)
      if field then
        table.insert(rows, field)
      end
    end
  end
  return ui.section { title = k.title, meta = k.plugin, rows }
end

local function material(m): Element?
  local s = m.material
  if not s then
    return nil
  end
  return ui.section {
    title = "Material",
    ui.choice { label = "Face", bind = "skin.face", value = s.face, options = s.faces },
    s.overridden and ui.button { label = "Use the brush material", action = "editor:reset_face" },
    ui.choice { label = "Material", bind = "skin.material", value = s.value, options = s.options, labels = s.labels },
    ui.number { label = "Tile size", unit = "m", bind = "skin.tile", value = s.tile, min = 0.001, commit = "enter" },
    ui.vector { label = "Offset (m)", bind = "skin.offset", value = s.offset, labels = { "U", "V" }, commit = "enter" },
    ui.number { label = "Rotation", unit = "°", bind = "skin.rotation", value = s.rotation, commit = "enter" },
  }
end

local function body(m): Element?
  local k = m.entity.kind
  if k.type ~= "linked_prop" then
    return nil
  end
  return ui.section {
    title = "Physics",
    ui.choice { label = "Body", bind = "selected.kind.body", value = k.body or "static", options = { "static", "dynamic" }, labels = { "Static", "Dynamic" } },
  }
end

local function cuts(m): Element?
  local c = m.cut
  if not c then
    return nil
  end
  local rows = {}
  for _, solid in c.solids do
    table.insert(rows, ui.toggle { label = solid.name, bind = "cut_target." .. solid.id, value = solid.on })
  end
  return ui.section {
    title = "Cuts",
    ui.note { text = if c.any then "Every solid it overlaps." else "Only the ticked solids." },
    rows,
    #rows == 0 and ui.note { text = "No solids to cut." },
  }
end

local function run(m): Element?
  local r = m.run
  if not r then
    return nil
  end
  return ui.section {
    title = "Run",
    meta = string.format("%d made", r.made),
    ui.note { text = string.format("%s: %s / %s", r.name, r.plugin, r.tool) },
    r.controls or ui.note { text = "This plugin or tool is not enabled in this project." },
    r.controls and ui.button { label = "Update", action = "editor:run:update" },
    r.refused == "update" and ui.button { label = "Overwrite", action = "editor:run:overwrite" },
    ui.button { label = "Detach", action = "editor:run:detach" },
    ui.button { label = "Remove", action = "editor:run:remove" },
    r.refused == "remove" and ui.button { label = "Overwrite and remove", action = "editor:run:remove_overwrite" },
  }
end

return function(_entity: Entity?, ctx: UiCtx): Made
  local m = ctx.inspector
  if m.state == "none" then
    return ui.note { text = "Select an object" }
  elseif m.state == "many" then
    return ui.section { title = string.format("%d objects selected", m.count) }
  elseif m.state == "draft" then
    local all = { ui.section { title = "Place " .. m.entity.name, model(m) } }
    for _, c in components(m) do
      table.insert(all, c)
    end
    return ruled(all)
  end
  local e = m.entity
  local identity = ui.section {
    title = e.name,
    meta = m.stem,
    m.modeler == "edit" and ui.button { label = "Edit in Modeler", action = "editor:edit_in_modeler" },
    m.modeler == "link" and ui.button { label = "Link Modeler source", action = "editor:link_source" },
  }
  local all = { identity, properties(m), body(m), kind(m), cuts(m), material(m) }
  for _, c in components(m) do
    table.insert(all, c)
  end
  table.insert(all, run(m))
  return ruled(all)
end
