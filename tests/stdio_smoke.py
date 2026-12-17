"""End-to-end Mapper stdio, persistence, and export smoke test."""
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile


def check(binary, root):
    # Never attach to a window the person running this has open.
    env = {**os.environ, "MAPPER_WINDOWS_DIR": str(root / "windows"),
           "FRIENDSLOP_DATA_DIR": str(root / "data")}
    with subprocess.Popen([binary, "--mcp"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, env=env) as mapper:
        request_id = 0

        def send(message):
            mapper.stdin.write(json.dumps({"jsonrpc": "2.0", **message}) + "\n")
            mapper.stdin.flush()

        def request(method, params=None):
            nonlocal request_id
            request_id += 1
            send({"id": request_id, "method": method, "params": params or {}})
            while reply := mapper.stdout.readline():
                response = json.loads(reply)
                if response.get("id") == request_id:
                    assert "error" not in response, response
                    return response["result"]
            raise RuntimeError("Mapper closed stdout before answering")

        def tool(tool_name, **arguments):
            result = request("tools/call", {"name": tool_name, "arguments": arguments})
            assert not result.get("isError"), result
            return result["structuredContent"]

        ready = request("initialize", {"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "smoke-test", "version": "1"}})
        assert ready["serverInfo"]["name"] == "mapper", ready
        assert "describe_op" in ready["instructions"]
        send({"method": "notifications/initialized"})
        doc = tool("open_map", name="Smoke test")["doc"]

        catalog = tool("describe_op")
        assert set(catalog["commands"]) == {"put", "delete"}
        assert "brush" in catalog["entity_kinds"]
        before = tool("inspect_map")
        brush = tool("describe_op", kind="brush")
        delete = tool("describe_op", kind="delete")
        assert brush["command_schema"] == delete["command_schema"]
        assert tool("inspect_map")["heads"] == before["heads"]
        example_id = brush["example"]["entity"]["id"]
        tool("shape_map", doc=doc, author="Test agent", description="Sculpt a hill", ops=[
            {"op": "terrain_create", "id": "hill", "center": [40, 0, 40], "size": [8, 8], "spacing": 1},
            {"op": "terrain_sculpt", "id": "hill", "mode": "raise", "at": [40, 40], "radius": 3, "amount": 2},
        ])
        assert max(tool("inspect_map")["project"]["entities"]["hill"]["kind"]["heights"]) == 2
        # Shaping the same field twice after one inspection must not conflict.
        for _ in range(2):
            tool("shape_map", doc=doc, author="Test agent", description="Raise again", ops=[
                {"op": "terrain_sculpt", "id": "hill", "mode": "raise", "at": [40, 40], "radius": 3, "amount": 1},
            ])
        tool("shape_map", doc=doc, author="Test agent", description="Group it",
             ops=[{"op": "group", "ids": ["hill"], "group": "land"}])
        # A script senses the map, patches an entity and sets the world, all as one edit.
        tool("shape_map", doc=doc, author="Test agent", description="Script senses", ops=[{
            "op": "script", "selection": ["hill"], "source": """
                local hit = map.space():raycast({40, 50, 40}, {0, -1, 0})
                assert(hit and hit.entity_id == selection[1], "raycast")
                assert(math.abs(hit.position[2] - 4) < 0.01, "hill top " .. hit.position[2])
                map.patch("hill", {name = "Sensed hill"})
                local w = map.world()
                w.clear_color = {1, 0, 0}
                map.set_world(w)
            """,
        }])
        sensed = tool("inspect_map")["project"]
        assert sensed["entities"]["hill"]["name"] == "Sensed hill", sensed["entities"]["hill"]["name"]
        assert sensed["world"]["clear_color"] == [1, 0, 0], sensed["world"]
        tool("edit_map", doc=doc, base_heads=tool("inspect_map")["heads"], author="Test agent",
             description="Remove the hill", commands=[{"command": "delete", "id": "hill"}])
        before = tool("inspect_map")
        tool("edit_map", doc=doc, base_heads=before["heads"], author="Test agent",
             description="Place the documented brush", commands=[brush["example"]])
        placed = tool("inspect_map")
        assert placed["project"]["entities"][example_id]["kind"]["type"] == "brush"
        tool("edit_map", doc=doc, base_heads=placed["heads"], author="Test agent",
             description="Delete the documented brush", commands=[delete["example"]])
        assert example_id not in tool("inspect_map")["project"]["entities"]

        asset = root / "crate.gltf"
        asset.write_text('{"asset":{"version":"2.0"},"scene":0,"scenes":[{}]}')
        obj = {
            "id": "crate", "name": "Crate", "revision": 0,
            "transform": {"translation": [0, 0, 0], "rotation": [0, 0, 0], "scale": [1, 1, 1]},
            "kind": {"type": "linked_prop", "asset": "crate.gltf"},
        }

        def put(description, suggest=False):
            current = tool("inspect_map")
            return tool("edit_map", doc=doc, base_heads=current["heads"],
                        author="Test agent", description=description, suggest=suggest,
                        commands=[{"command": "put", "entity": obj}])

        put("Place crate")
        obj["transform"]["translation"][0] = 2
        put("Move crate")
        assert tool("inspect_map")["project"]["entities"]["crate"]["transform"]["translation"] == [2, 0, 0]
        assert tool("map_history", doc=doc, author="Test agent")["changed"]
        assert put("Suggest moving crate", suggest=True)["proposal"]
        assert len(tool("list_proposals", doc=doc)["proposals"]) == 1
        assert tool("inspect_map")["project"]["entities"]["crate"]["transform"]["translation"] == [0, 0, 0]
        path = root / "demo.map"
        tool("save_map", doc=doc, path=str(path))
        # Install a plugin, enable it for this map's project and run it.
        example = Path(__file__).resolve().parent.parent / "examples/plugins/houses"
        tool("manage_plugins", doc=doc, action="install", path=str(example))
        tool("manage_plugins", doc=doc, action="enable", id="houses")
        listed = tool("list_plugins", doc=doc)
        assert [(p["plugin"]["id"], p["enabled"], p["preinstalled"]) for p in listed["plugins"] if p["plugin"]["id"] in ("city", "houses")] == [("city", True, True), ("houses", True, False)], listed
        tool("shape_map", doc=doc, author="Test agent", description="A terrace", ops=[
            {"op": "plugin", "plugin": "houses", "tool": "terrace", "args": {"count": 2, "at": [60, 60]}}])
        assert "terrace-1-2" in tool("inspect_map")["project"]["entities"]
        tool("shape_map", doc=doc, author="Test agent", description="A lane", ops=[
            {"op": "road", "id": "lane-1", "preset": "lane", "points": [[0, 0, 200], [40, 0, 200]]}])
        roads = [e["kind"] for i, e in tool("inspect_map")["project"]["entities"].items() if i.startswith("lane-1") and "profile" in e["kind"]]
        assert roads and all(r["profile"]["lane_width"] == 3.0 for r in roads), roads
        tool("shape_map", doc=doc, author="Test agent", description="One more house",
             ops=[{"op": "plugin", "run": "terrace-1", "args": {"count": 3}}])
        made = tool("inspect_map")["project"]["entities"]
        assert "terrace-1-3" in made and made["terrace-1"]["kind"]["args"]["at"] == [60, 60], made["terrace-1"]
        # Undo the update, the lane road, then the run.
        for _ in range(3):
            tool("map_history", doc=doc, author="Test agent", redo=False)
        assert "terrace-1-2" not in tool("inspect_map")["project"]["entities"]
        tool("save_map", doc=doc)
        out = root / "demo.bsn"
        tool("export_map", doc=doc, path=str(out))
        assert "crate.gltf" in out.read_text()
        sidecar = json.loads(out.with_suffix(".map.json").read_text())
        assert sidecar["entities"][0]["translation"] == [0, 0, 0]
        mapper.stdin.close()

    with subprocess.Popen([binary, "--mcp", "--open", str(path)], stdin=subprocess.PIPE,
                          stdout=subprocess.PIPE, text=True, env=env) as reopened:
        reopened.stdin.write(json.dumps({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": {"protocolVersion": "2025-06-18", "capabilities": {},
                       "clientInfo": {"name": "smoke-test", "version": "1"}},
        }) + "\n")
        reopened.stdin.flush()
        assert json.loads(reopened.stdout.readline()).get("result")
        for payload in (
            {"method": "notifications/initialized"},
            {"id": 2, "method": "tools/call", "params": {"name": "inspect_map", "arguments": {}}},
        ):
            reopened.stdin.write(json.dumps({"jsonrpc": "2.0", **payload}) + "\n")
        reopened.stdin.flush()
        project = json.loads(reopened.stdout.readline())["result"]["structuredContent"]["project"]
        assert project["entities"]["crate"]["transform"]["translation"] == [0, 0, 0]
        reopened.stdin.close()


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="mapper-stdio-") as directory:
        check(str(Path(sys.argv[1]).resolve()), Path(directory))
    print("Mapper stdio smoke passed")
