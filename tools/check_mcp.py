"""Checks that a built program can serve an AI assistant.

    python3 tools/check_mcp.py PROGRAM...

An assistant's program starts darkRGB with "mcp" and talks to it over its
standard input and output. That is easy to break without a test noticing: on
Windows the app is a windowed program, which has no terminal of its own, and
an AppImage has a launcher that could print something first. So each program is
started the way an assistant would, asked for its tools, and expected to answer
with that and nothing else, and to stop when its input ends.
"""

import json
import os
import subprocess
import sys

VERSION = {"_meta": {"io.modelcontextprotocol/protocolVersion": "2026-07-28"}}
ASKED = [
    {"jsonrpc": "2.0", "id": 1, "method": "server/discover", "params": VERSION},
    {"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": VERSION},
    {"jsonrpc": "2.0", "id": 3, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}},
    # Nothing is running here to do it, and it should say that.
    {"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "get_show", "arguments": {}}},
]


def check(program):
    """What is wrong with how a program answers, or None."""
    # Build machines cannot mount an AppImage; it can unpack itself instead.
    env = dict(os.environ, APPIMAGE_EXTRACT_AND_RUN="1")
    env.pop("DISPLAY", None)
    sent = "".join(json.dumps(line) + "\n" for line in ASKED)
    try:
        # A port nothing listens on, whatever else this machine runs.
        done = subprocess.run(
            [os.path.abspath(program), "mcp", "--port", "9"], input=sent.encode(), capture_output=True, timeout=60, env=env
        )
    except subprocess.TimeoutExpired:
        return "it did not stop when its input ended"
    lines = done.stdout.decode("utf-8", "replace").splitlines()
    try:
        said = {line["id"]: line for line in map(json.loads, lines)}
    except (ValueError, KeyError, TypeError):
        return f"it printed something that is not an answer: {lines[:3]}"
    if sorted(said) != [1, 2, 3, 4]:
        errors = done.stderr.decode("utf-8", "replace")[-500:]
        return f"it answered {sorted(said)} of 1 to 4 (exit {done.returncode}): {errors}"
    if said[1]["result"]["supportedVersions"] != ["2026-07-28"] or len(said[2]["result"]["tools"]) < 10:
        return "it does not offer what it should"
    if said[3]["result"]["protocolVersion"] != "2025-06-18":
        return "it does not speak the older protocol"
    if "not running" not in said[4]["result"]["content"][0]["text"]:
        return f"a call was answered with {said[4]}"
    return None


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    failed = False
    for program in sys.argv[1:]:
        wrong = check(program)
        failed |= wrong is not None
        print(f"{program}: {wrong or 'serves an assistant'}")
    sys.exit(failed)


if __name__ == "__main__":
    main()
