"""Minimal parser for Valve KeyValues (KV1) text files, as used in Dota 2 scripts.

Handles quoted and bare tokens, // comments, nested blocks and #base includes.
Blocks become dicts; when a key repeats inside one block, the later value wins,
which matches how the game merges overrides.
"""

from pathlib import Path


def _tokens(text):
    i, n = 0, len(text)
    while i < n:
        c = text[i]
        if c in " \t\r\n":
            i += 1
        elif text.startswith("//", i):
            j = text.find("\n", i)
            i = n if j < 0 else j
        elif c in "{}":
            yield c
            i += 1
        elif c == '"':
            j = i + 1
            buf = []
            while j < n and text[j] != '"':
                if text[j] == "\\" and j + 1 < n:
                    buf.append({"n": "\n", "t": "\t"}.get(text[j + 1], text[j + 1]))
                    j += 2
                else:
                    buf.append(text[j])
                    j += 1
            yield "".join(buf)
            i = j + 1
        else:
            j = i
            while j < n and text[j] not in " \t\r\n{}\"":
                j += 1
            yield text[i:j]
            i = j


def _parse_block(tokens):
    out = {}
    for key in tokens:
        if key == "}":
            return out
        value = next(tokens)
        if value == "{":
            sub = _parse_block(tokens)
            if isinstance(out.get(key), dict):
                out[key].update(sub)
            else:
                out[key] = sub
        else:
            # Conditional suffixes like [$WIN32] would show up as their own token; skip them.
            out[key] = value
    return out


def load(path):
    """Parse a KV file and merge any #base files it lists (resolved next to it)."""
    path = Path(path)
    text = path.read_text(encoding="utf-8-sig", errors="replace")
    bases, body = [], []
    for line in text.splitlines():
        s = line.strip()
        if s.lower().startswith("#base"):
            bases.append(s.split(None, 1)[1].strip().strip('"'))
        else:
            body.append(line)
    root = _parse_block(iter(_tokens("\n".join(body))))
    for base in bases:
        base_path = path.parent / base
        if not base_path.exists():
            continue
        for top, block in load(base_path).items():
            if isinstance(block, dict):
                # The including file wins over its bases.
                merged = dict(block)
                merged.update(root.get(top, {}))
                root[top] = merged
            else:
                root.setdefault(top, block)
    return root
