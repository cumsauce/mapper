# Mapper agent guide

Mapper is a standalone Bevy level editor with a stdio MCP interface. Maps use
meters, Y up, and ground at y = 0. Start with [the current status](STATUS.md)
for a handoff or [the MCP reference](docs/mcp.md) for tool calls and examples.

## Work on a map

- Start the service with `mapper --mcp`. When a Mapper window is open, it works
  in that window's map (`inspect_map` reports `window: true`); otherwise it is
  headless. `mapper --mcp --join INVITE` edits a map shared from another
  machine. Treat invite files as credentials.
- Call `inspect_map` first. Keep its `doc`, `heads`, and stable entity IDs.
  Use `describe_op` to look up edit commands and entity kinds.
- Submit related changes together with `edit_map`. Pass the inspected heads
  as `base_heads` and supply a UUID as `operation_id`. A `put` sends the
  full authored entity. For an update, copy the inspected entity and change
  the intended fields. Use `suggest: true` when the user wants review.
- A timeout leaves the outcome uncertain. Refresh the snapshot or retry the
  same request with its original operation ID and base heads. On a conflict,
  inspect again and reconcile the intended fields before submitting a new edit.
- Check measured results with the relevant sense. Use `view_map` for visual
  review and `audit_map` before exporting. Save and export through Mapper.

## Work on the editor

- The HTML designs are the source of truth for the editor's UI:
  `../modeler/design/mapper/index.html`, with shared components and tokens in
  `../modeler/design/index.html`. For a UI change, update the design first,
  then make `src/desktop.rs` match it. Where the two differ, the design wins.
  Preview them with the `design` configuration in `.claude/launch.json`.
- Keep agent setup client-neutral. Put shared instructions in this file and
  the linked docs. See [README](README.md) for build and regression commands.
- The authoritative edit types live in `src/lib.rs`, MCP in `src/mcp.rs`,
  diagnostics in `src/diagnostics`, and native UI in `src/desktop.rs`.
  Reuse the shared crates in the sibling Modeler repository.
- After verifying a build on macOS, run
  `scripts/install-macos.sh <verified-binary>` and check the installed app.
  Update [STATUS.md](STATUS.md) with the evidence and any open work.
