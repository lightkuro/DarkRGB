#!/usr/bin/env python3
"""Fails if a Linux build needs a newer glibc than it promises.

    python3 tools/check_glibc.py 2.35 dist installers/*.deb installers/*.AppImage

A program asks for the glibc of the system it was built on, and does not
start on a system with an older one. Nothing in a build or its tests shows
that, because they run where it was built. So every file handed out is
checked: programs as they are, and everything inside a folder, a .deb or an
AppImage.

It needs Python, `objdump` (binutils) and `dpkg-deb`.
"""

import pathlib
import re
import subprocess
import sys
import tempfile

# In `objdump -p`, a version the file needs: hash, flags, index, name.
NEEDS = re.compile(r"^\s+0x[0-9a-f]+ 0x[0-9a-f]+ \d+ GLIBC_(\S+)$", re.MULTILINE)
# Marks a file whose relocations are packed in a way glibc reads since 2.36.
NAMED = {"ABI_DT_RELR": (2, 36)}


def number(version: str) -> tuple[int, ...]:
    return NAMED.get(version) or tuple(int(part) for part in version.split("."))


def text(version: tuple[int, ...]) -> str:
    return ".".join(str(part) for part in version)


def is_elf(path: pathlib.Path) -> bool:
    if path.is_symlink() or not path.is_file():
        return False
    with path.open("rb") as file:
        return file.read(4) == b"\x7fELF"


def run(*command: str, cwd: str | None = None) -> str:
    return subprocess.run(command, cwd=cwd, check=True, capture_output=True, text=True, errors="replace").stdout


def needed(path: pathlib.Path) -> tuple[int, ...]:
    """The newest glibc a program or library asks for, (0,) if none."""
    return max((number(v) for v in NEEDS.findall(run("objdump", "-p", str(path)))), default=(0,))


def symbols(path: pathlib.Path, limit: tuple[int, ...]) -> list[str]:
    """What it uses that is newer than `limit`."""
    found = re.findall(r"\(?GLIBC_([\d.]+)\)?\s+(\S+)$", run("objdump", "-T", str(path)), re.MULTILINE)
    return sorted(f"{name} ({version})" for version, name in found if number(version) > limit)


def check(target: pathlib.Path, limit: tuple[int, ...]) -> bool:
    """Checks one thing that is handed out, and says how it did."""
    with tempfile.TemporaryDirectory() as folder:
        files = [target]
        if target.is_dir():
            files = list(target.rglob("*"))
        elif target.suffix == ".deb":
            run("dpkg-deb", "--extract", str(target), folder)
            files = list(pathlib.Path(folder).rglob("*"))
        elif target.suffix == ".AppImage":
            target.chmod(target.stat().st_mode | 0o111)
            run(str(target.resolve()), "--appimage-extract", cwd=folder)
            files += pathlib.Path(folder).rglob("*")

        found = [(needed(path), path) for path in files if is_elf(path)]
        if not found:
            print(f"::error::{target}: no programs found in it to check")
            return False
        newest = max(version for version, _ in found)
        print(f"{target}: {len(found)} programs and libraries, needs glibc {text(newest)}")
        for version, path in sorted(found):
            if version > limit:
                name = path.relative_to(folder) if path.is_relative_to(folder) else path
                uses = ", ".join(symbols(path, limit)) or "no single function"
                print(f"::error::{name} in {target.name} needs glibc {text(version)}, above {text(limit)}: {uses}")
        return newest <= limit


def main() -> int:
    if len(sys.argv) < 3:
        print(__doc__)
        return 2
    limit = number(sys.argv[1])
    # Every one is checked, so one run shows everything that is wrong.
    results = [check(pathlib.Path(name), limit) for name in sys.argv[2:]]
    return 0 if all(results) else 1


if __name__ == "__main__":
    sys.exit(main())
