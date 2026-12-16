# Spine. Copyright (c) 2026 Red CodeK and na7mur. All rights reserved.
# Proprietary: no copying, redistribution, derivative works or AI training without written permission. See LICENSE.
"""Saves a Claude Code chat as plain text, and optionally the files it touched as a separate zip.  Local only.

  python export_chat.py [--session ID] [--files] [--redact] [--out FOLDER]
"""
from __future__ import annotations

import argparse
import json
import os
import re
import sys
import time
import zipfile
from pathlib import Path

# Never bundled, whatever the chat did with them.
SECRET_FILE = re.compile(r"(?i)(^\.env|\.pem$|\.key$|\.pfx$|\.p12$|secret|credential|webhook|token|password|id_rsa|id_ed25519|\.claude\.json$)")
NOISE = re.compile(r"<(system-reminder|local-command-\w+|command-\w+)>.*?</\1>", re.S)
MAX_FILE = 5_000_000


def find_chat(session: str) -> Path:
    projects = Path(os.environ.get("CLAUDE_CONFIG_DIR") or Path.home() / ".claude") / "projects"
    found = list(projects.glob(f"*/{session}.jsonl" if session else "*/*.jsonl"))
    if not found:
        raise SystemExit("No chat found.")
    return max(found, key=lambda p: p.stat().st_mtime)


def read_chat(path: Path) -> tuple[list[str], list[str]]:
    """(the conversation as markdown blocks, every file path it named)."""
    blocks, files, last = [], [], ""
    for raw in path.read_text("utf-8", "replace").splitlines():
        try:
            entry = json.loads(raw)
        except ValueError:
            continue
        if entry.get("type") not in ("user", "assistant") or entry.get("isMeta") or entry.get("isSidechain"):
            continue
        content = (entry.get("message") or {}).get("content")
        parts = [{"type": "text", "text": content}] if isinstance(content, str) else content or []
        said = "User" if entry["type"] == "user" else "Assistant"
        for part in parts:
            if part.get("type") == "text":
                text = NOISE.sub("", part.get("text", "")).strip()
                if not text:
                    continue
                if said == "User":
                    files += re.findall(r'@?"([A-Za-z]:\\[^"\n]+)"', text) + re.findall(r"@([A-Za-z]:\\\S+)", text)
                blocks.append(text if said == last else f"## {said}\n\n{text}")
                last = said
            elif part.get("type") == "tool_use":
                given = part.get("input") or {}
                target = given.get("file_path") or given.get("notebook_path")
                if target:
                    files.append(target)
                note = given.get("description") or (Path(target).name if target else "")
                blocks.append(f"> used {part.get('name')}" + (f": {note}" if note else ""))
    return blocks, list(dict.fromkeys(files))


def main(argv: list[str] | None = None) -> int:
    args = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    args.add_argument("--session", default=os.environ.get("CLAUDE_CODE_SESSION_ID", ""))
    args.add_argument("--files", action="store_true")
    args.add_argument("--redact", action="store_true")
    args.add_argument("--out", default=str(Path.home() / "Documents" / "Spine"))
    given = args.parse_args(argv)

    clean = lambda text: text
    if given.redact:
        sys.path.insert(0, str(Path(__file__).resolve().parent))
        from mcp_server import scrub as clean  # the same rules the MCP server uses

    blocks, files = read_chat(find_chat(given.session))
    out = Path(given.out)
    out.mkdir(parents=True, exist_ok=True)
    stamp = time.strftime("%Y%m%d-%H%M%S")
    chat = out / f"chat-{stamp}.md"
    chat.write_text("# Chat export\n\n" + "\n\n".join(clean(b) for b in blocks) + "\n", "utf-8")
    print(f"chat: {chat}")
    if not given.files:
        return 0
    bundle, taken, left = out / f"chat-{stamp}-files.zip", set(), []
    with zipfile.ZipFile(bundle, "w", zipfile.ZIP_DEFLATED) as z:
        for name in files:
            f = Path(name)
            try:
                if not f.is_file():
                    continue
                if SECRET_FILE.search(f.name) or f.stat().st_size > MAX_FILE:
                    left.append(f.name)
                    continue
                data = f.read_bytes()
                if given.redact:
                    if b"\0" in data[:4000]:       # cannot be cleaned, so it stays out
                        left.append(f.name)
                        continue
                    data = clean(data.decode("utf-8", "replace")).encode()
            except OSError:
                left.append(f.name)
                continue
            inside, n = f.name, 1
            while inside.lower() in taken:
                n += 1
                inside = f"{f.stem}-{n}{f.suffix}"
            taken.add(inside.lower())
            z.writestr(inside, data)
    print(f"files: {bundle} ({len(taken)} included)")
    if left:
        print("left out (secret-looking, too big or unreadable): " + ", ".join(left[:30]))
    return 0


if __name__ == "__main__":
    sys.exit(main())
