-- The status bar: the camera hint on the left, the brush's dimensions and the
-- status line on the right. Values come from `ctx.footer`, which Rust
-- redraws in place when they change.
return function(ctx: UiCtx): Made
  local f = ctx.footer
  local row = {
    ui.label { text = f.hint, tone = "dim" },
    ui.spacer {},
  }
  if f.brush ~= "" then
    table.insert(row, ui.label { text = f.brush, tone = "accent" })
  end
  table.insert(row, ui.label { text = f.status, tone = "fg" })
  return ui.row(row)
end
