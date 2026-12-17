-- The people editing the map and their suggested edits, under the
-- Inspector. Values come from `ctx.people`
-- (crates/mapper_desktop/src/people_ui.rs).

return function(ctx: UiCtx): Made
  local p = ctx.people
  local out: { Element } = {}
  if p.presence and #p.people > 0 then
    local rows = {}
    for _, person in p.people do
      table.insert(rows, ui.label { text = person.name .. (if person.agent then " · agent" else ""), tone = "fg" })
      local buttons: { Element } = {
        ui.button { label = "Follow", action = "editor:follow:" .. person.id, on = person.following },
      }
      if p.host then
        table.insert(buttons, ui.button {
          label = if person.suggest then "Revoke suggest" else "Allow suggest",
          action = "editor:suggest:" .. person.id .. ":" .. (if person.suggest then "off" else "on"),
          on = person.suggest,
        })
        table.insert(buttons, ui.button { label = "Disconnect", action = "editor:revoke:" .. person.id })
      end
      table.insert(rows, ui.row { buttons })
    end
    table.insert(out, ui.section { title = "Collaborators", rows })
  end
  if #p.proposals > 0 then
    local rows = {}
    for _, s in p.proposals do
      table.insert(rows, ui.label { text = s.author .. " · " .. s.description, tone = "fg" })
      table.insert(rows, ui.row {
        ui.button { label = "Preview", action = "editor:preview:" .. s.id, on = s.previewing },
        ui.button { label = "Accept", action = "editor:accept:" .. s.id },
        ui.button { label = "Reject", action = "editor:reject:" .. s.id },
      })
    end
    table.insert(out, ui.section { title = "Suggestions", rows })
  end
  return out
end
