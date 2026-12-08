"""The Lean source text that `scripts/check.sh` scans: comments and literals blanked out."""
import re

# a char literal: 'a', '\'', '\"', '\\', '\n', '\x41', '\u{3bb}'
CHAR = re.compile(r"'(\\(x[0-9a-fA-F]{2}|u\{[0-9a-fA-F]+\}|.)|[^\\'\n])'")


def code_only(s):
    """Blank out (nested) block comments, line comments, char and string literals; keep the line
    structure. Literals are recognised first, so a "/-" or "--" inside a string does not start a
    comment, and a '"' does not start a string."""
    out, depth, i, in_str = [], 0, 0, False
    while i < len(s):
        ch = s[i]
        if in_str:
            if ch == "\\":
                out.append("\n" * s.count("\n", i, i + 2)); i += 2; continue
            if ch == '"': in_str = False
            if ch == "\n": out.append(ch)
            i += 1; continue
        if s.startswith("/-", i): depth += 1; i += 2; continue
        if s.startswith("-/", i) and depth: depth -= 1; i += 2; continue
        if depth:
            if ch == "\n": out.append(ch)
            i += 1; continue
        if s.startswith("--", i):
            while i < len(s) and s[i] != "\n": i += 1
            continue
        # outside an identifier (`h'`, `x'y'` are names), a quote starts a char literal
        after_name = i > 0 and (s[i-1].isalnum() or s[i-1] in "_'.!?")
        if ch == "'" and not after_name:
            m = CHAR.match(s, i)
            if m: out.append("' '"); i = m.end(); continue
        # raw string r"...", r#"..."#: no escapes inside
        if ch == "r" and (i == 0 or not (s[i-1].isalnum() or s[i-1] in "_'.")):
            j = i + 1
            while j < len(s) and s[j] == "#": j += 1
            if j < len(s) and s[j] == '"':
                close = '"' + "#" * (j - i - 1)
                end = s.find(close, j + 1)
                end = len(s) if end < 0 else end + len(close)
                out.append("\n" * s.count("\n", i, end)); i = end; continue
        if ch == '"': in_str = True; i += 1; continue
        out.append(ch); i += 1
    return "".join(out)
