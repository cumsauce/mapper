> Historical: the brief the city port was done from. The Rust it mentions is gone (see [generators](generators.md) and [architecture](architecture.md)).

# Porting brief (internal, for the agents doing the Luau ports)

Historical: the ports are finished and the Rust reference and the parity
checks (`parity.rs`, `prefer_luau`) it mentions are deleted.

Read `docs/generators.md`, the header of `src/generate/mod.rs`, and
`src/generate/api.rs` first. They define the Luau API a generator gets.

## Rules

- **No git worktrees, no git writes** (no commit, checkout, stash, reset). Work
  in this checkout. Other agents are editing other files at the same time.
- **Edit only the files your brief lists.** Never edit `src/generate/api.rs`,
  `src/generate/mod.rs`, `src/generate/parity.rs`, `src/plugin.rs`,
  `builtin/city/plugin.json`, `src/lib.rs` or the Rust under `src/roads/`:
  those stay as the reference until the switch-over. If you truly need a change
  there, say so in your report instead.
- Keep your Rust files compiling at every save (write a whole file in one go and
  run `cargo check --features desktop --tests` straight after). If the build
  fails in someone else's file, wait a minute and retry; do not touch it.
- Do **not** run the full test suite. Run only your own parity tests:
  `cargo test --lib generate::parity_tests::<area>` and `cargo test --lib generate::tests`.
- Luau notes: vectors are plain arrays `{x, y, z}` / `{x, z}` (1-based, the
  same as JSON arrays); `ctx.entities(kind)` returns entities as the MCP JSON
  (`e.kind.type`, `e.kind.<field>`, `e.transform`). Optional JSON fields are
  absent, not `nil`-with-key. Empty lists must be handled as absent. `require("a/b")`
  loads `builtin/city/lib/a/b.luau`. Luau has no integer type: use `math.floor`.
  Whole-number checks and 0-vs-1 indexing are the usual traps. The Rust version
  is the specification; keep the same operation order so results match.
- Heavy loops belong in Rust natives (your own `src/roads/generator/<area>.rs`,
  registered inside its `install`); decisions and layout belong in Luau.
- Output ids and order must equal the Rust version's: `owner#n` mesh patches
  come from `d:emit(owner, name, group)` exactly like `Drawing::entities`.
- Generators are pure and deterministic; seed from ids (`geo.seed`), never time.
- Parity: `crate::generate::parity::compare(&project)` lowers a project in Rust
  and again through the generators (`prefer_luau`) and diffs every lowered
  entity (material, vertex and index counts, bounds, area) and the warnings.
  Write tests in your `src/generate/parity_tests/<area>.rs` that build projects
  (see `src/roads/tests.rs` for how: `roads(json!([...]))`-style helpers that run
  shaping ops on an `Editor`) covering each feature your area has, and make them
  pass. Vertex ORDER may differ; counts, bounds and area must match.
- Your final report (under 300 words): files written, which Rust features are
  ported and which are not (with the reason), natives added, parity tests and
  whether they pass, and anything you need changed in files you may not edit.
