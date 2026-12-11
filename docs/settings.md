# Editor settings

Mapper's own settings, the same for every map you open, live in one Luau file:

- macOS: `~/Library/Application Support/friendslop/mapper/settings.luau`
- elsewhere: `~/.local/share/friendslop/mapper/settings.luau`

(`FRIENDSLOP_DATA_DIR` moves it, as it moves the installed plugins beside it.)
Mapper writes the file with every setting at its default the first time it
starts. Edit and save it while Mapper runs: the window reads it again within
half a second and says "Settings applied". A mistake (a syntax error, a
misspelled name, a value out of range) shows in the status bar instead, and
the last good settings stay.

The file is a script that returns a table. It runs sandboxed: no files, no
network, a second at most. Leave a setting out for its default.

```lua
return {
	camera = {
		speed = 18, -- meters a second with W A S D, Q and E
		sprint = 6, -- times faster while Shift is held
		look = 0.003, -- radians the view turns per pixel dragged
	},
}
```

| Setting | Default | What it does |
| --- | --- | --- |
| `camera.speed` | 18 | Meters a second the camera flies. Over 0. |
| `camera.sprint` | 6 | How many times faster while Shift is held. Over 0. |
| `camera.look` | 0.003 | Radians the view turns per pixel dragged with the right button. Over 0. |

Settings that belong to one map (its name, the plugins it uses) stay in the
map, in **Settings**. The code is `crates/mapper_desktop/src/prefs.rs`; add a
setting there with its default, to `TEMPLATE`, and to this table.
