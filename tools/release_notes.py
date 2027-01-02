#!/usr/bin/env python3
"""Prints the GitHub release notes of one version from crates/horizon-client/assets/release_notes.txt.

Usage: tools/release_notes.py 1.1.3
The same file feeds the update list inside the app, so the two always match.
"""
import sys
from pathlib import Path

LABELS = {"new": "Baru", "fast": "Lebih cepat", "fix": "Perbaikan"}
SOURCE = Path(__file__).resolve().parents[1] / "crates/horizon-client/assets/release_notes.txt"


def notes_for(version: str) -> list[str]:
    lines, inside = [], False
    for raw in SOURCE.read_text(encoding="utf-8").splitlines():
        if raw.startswith("# ") and "|" in raw:
            inside = raw[2:].split("|")[0].strip() == version
        elif inside and raw.count("|") >= 2:
            kind, text = (part.strip() for part in raw.split("|")[:2])
            lines.append(f"{LABELS[kind]}: {text}")
    return lines


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: release_notes.py VERSION", file=sys.stderr)
        return 2
    version = sys.argv[1]
    lines = notes_for(version)
    if not lines:
        print(f"No notes for {version} in {SOURCE.name}", file=sys.stderr)
        return 1
    print("Unduh di https://luminyxx.netlify.app\n")
    print("\n".join(lines))
    print("\nLumiNyx Launcher. Based on Horizon Android by GoyDevv (MIT). Not affiliated with Mojang or Microsoft.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
