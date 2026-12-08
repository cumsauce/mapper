"""Run one Mapper host and three attached editors over real Iroh connections."""
import json
import os
from concurrent.futures import ThreadPoolExecutor
from contextlib import ExitStack
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import uuid


class Mapper:
    def __init__(self, processes, binary, *args):
        self.process = subprocess.Popen(
            [binary, "--mcp", *args],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            text=True,
            env={**os.environ, "MAPPER_LOCAL_ONLY": "1", "MAPPER_WINDOWS_DIR": os.environ["MAPPER_WINDOWS_DIR"]},
        )
        processes.callback(self.close)
        self.request_id = 0
        self.request("initialize", {
            "protocolVersion": "2025-06-18",
            "capabilities": {},
            "clientInfo": {"name": "mapper-multiplayer-smoke", "version": "1"},
        })
        self.send({"method": "notifications/initialized"})

    def send(self, message):
        self.process.stdin.write(json.dumps({"jsonrpc": "2.0", **message}) + "\n")
        self.process.stdin.flush()

    def request(self, method, params):
        self.request_id += 1
        self.send({"id": self.request_id, "method": method, "params": params})
        while line := self.process.stdout.readline():
            response = json.loads(line)
            if response.get("id") == self.request_id:
                return response
        raise RuntimeError(f"Mapper stopped responding to {method}")

    def tool(self, tool_name, *, fails=False, **args):
        message = self.request("tools/call", {"name": tool_name, "arguments": args})
        result = message.get("result", {})
        if fails:
            assert "error" in message or result.get("isError"), message
            return message
        assert "error" not in message and not result.get("isError"), message
        return result["structuredContent"]

    def inspect(self):
        return self.tool("inspect_map")

    def close(self):
        self.process.stdin.close()
        try:
            self.process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            self.process.kill()
            self.process.wait()


def until(label, callback, timeout=25):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        value = callback()
        if value:
            return value
        time.sleep(.12)
    raise AssertionError(label)


def put(client, snapshot, entity, *, operation_id=None, fails=False, suggest=False):
    return client.tool(
        "edit_map",
        fails=fails,
        doc=snapshot["doc"],
        base_heads=snapshot["heads"],
        operation_id=operation_id or str(uuid.uuid4()),
        author="Smoke editor",
        description="Edit box",
        suggest=suggest,
        commands=[{"command": "put", "entity": entity}],
    )


def check(binary, directory):
    os.environ["MAPPER_WINDOWS_DIR"] = str(directory / "windows")
    human, first, second = [directory / f"{role}.invite" for role in ("human", "first", "second")]
    late = directory / "late.invite"
    with ExitStack() as processes:
        host = Mapper(processes, binary, "--share", human, "--invite-agent", first,
                      "--invite-agent", second, "--invite-agent", late)
        alice, bot1, bot2 = [
            Mapper(processes, binary, "--join", invite, "--name", name)
            for invite, name in ((human, "Alice"), (first, "First agent"), (second, "Second agent"))
        ]
        for client in (alice, bot1, bot2):
            until("Peer did not connect", lambda client=client: client.inspect()["connected"])

        box = {
            "id": "box", "name": "Box", "revision": 0,
            "transform": {"translation": [0, 0, 0], "rotation": [0, 0, 0], "scale": [1, 1, 1]},
            "kind": {"type": "brush", "operation": "add", "size": [2, 1, 2], "material": "#938B80"},
        }
        put(alice, alice.inspect(), box)
        for agent in (bot1, bot2):
            until("Peer did not see human placement", lambda agent=agent: "box" in agent.inspect()["project"]["entities"])

        origin = bot1.inspect()
        rename = {**box, "name": "Workshop box"}
        move = {**box, "transform": {**box["transform"], "translation": [2, 0, 0]}}
        operation = str(uuid.uuid4())
        with ThreadPoolExecutor(max_workers=2) as pool:
            futures = [
                pool.submit(put, bot1, origin, rename, operation_id=operation),
                pool.submit(put, bot2, origin, move),
            ]
            for future in futures:
                assert future.result()["proposal"] is None
        put(bot1, origin, rename, operation_id=operation)
        put(bot2, origin, {**box, "name": "Conflicting name"}, fails=True)
        result = host.inspect()["project"]["entities"]["box"]
        assert result["name"] == rename["name"], result
        assert result["transform"]["translation"] == [2, 0, 0], result

        bot1.tool("map_history", doc=origin["doc"], author="First agent")
        result = host.inspect()["project"]["entities"]["box"]
        assert result["name"] == "Box" and result["transform"]["translation"] == [2, 0, 0], result

        proposal = put(bot2, host.inspect(), {**result, "name": "Proposed box"}, suggest=True)
        assert proposal["proposal"]
        assert host.inspect()["project"]["entities"]["box"]["name"] == "Box"
        assert host.tool("list_proposals", doc=origin["doc"])["proposals"][0]["author"] == "Second agent"

        # A process that is already running can join, and may set the sky.
        bot3 = Mapper(processes, binary)
        joined = bot3.tool("join_map", invite=str(late), name="Late agent")
        assert joined["entities"] == 1, joined
        world = bot3.inspect()["project"]["world"]
        world["clear_color"] = [0.5, 0.75, 1.0]
        bot3.tool("set_world", doc=joined["doc"], author="Late agent", world=world)
        assert host.inspect()["project"]["world"]["clear_color"] == [0.5, 0.75, 1.0]
        bot3.tool("join_map", invite=str(late), fails=True)


if __name__ == "__main__":
    with tempfile.TemporaryDirectory(prefix="mapper-multiplayer-smoke-") as temp:
        check(str(Path(sys.argv[1]).resolve()), Path(temp))
    print("Mapper multiplayer smoke passed")
