"""An agent's `mapper --mcp` works in the map a window has open."""
import json
import os
from contextlib import ExitStack
from pathlib import Path
import sys
import tempfile

from multiplayer_smoke import Mapper, put, until


def check(binary, directory):
    os.environ["MAPPER_WINDOWS_DIR"] = str(directory / "w")
    saved = directory / "level.map"
    box = {
        "id": "box", "name": "Box", "revision": 0,
        "transform": {"translation": [0, 0, 0], "rotation": [0, 0, 0], "scale": [1, 1, 1]},
        "kind": {"type": "brush", "operation": "add", "size": [2, 1, 2], "material": "#938B80"},
    }
    with ExitStack() as processes:
        setup = Mapper(processes, binary)
        setup.tool("open_map", name="Level")
        setup.tool("save_map", doc=setup.inspect()["doc"], path=str(saved))

        # `--offer` stands in for an editor window showing the saved file.
        early = Mapper(processes, binary)
        assert not early.inspect()["window"]
        with ExitStack() as showing:
            window = Mapper(showing, binary, "--open", str(saved), "--offer")
            seen = until("Agent did not find the window",
                         lambda: (state := early.inspect())["window"] and state)
            put(early, seen, box)
            assert "box" in window.inspect()["project"]["entities"]

            # Opening the same file joins the window; another map stays private.
            other = Mapper(processes, binary)
            assert other.tool("open_map", path=str(saved))["window"]
            other.tool("open_map", name="Scratch")
            assert not other.inspect()["window"]

        early.tool("inspect_map", fails=True)
        assert not early.inspect()["window"]


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="mw-", dir="/tmp") as temp:
        check(str(Path(sys.argv[1]).resolve()), Path(temp))
    print("Mapper window smoke passed")
