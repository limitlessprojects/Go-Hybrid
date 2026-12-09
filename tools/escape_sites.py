#!/usr/bin/env python3
"""escape_sites.py — Find capture-write-at-foreign-call-boundary triples.

M1 deliverable for W-016 wildcard (A5 Go-escape check-site).

Scans a .hy file and emits every (capture, closure, foreign-call) triple
where:
  1. A closure captures a mutable binding from its enclosing scope
  2. The closure body writes (assigns to) that captured binding
  3. The closure is passed as an argument to a foreign (Go package) call

Usage:
    python tools/escape_sites.py <file.hy>

M1 kill criteria:
  - examples/06-http-server/program.hy must yield exactly 0 triples
  - tests/checker-corpus/10-a5-http-handler-capture.hy must yield exactly 1 triple
"""

import re
import sys

_KEYWORDS = frozenset({
    "break", "case", "chan", "const", "continue", "default", "defer", "else",
    "fallthrough", "fn", "for", "func", "go", "goto", "if", "import", "in",
    "interface", "let", "map", "mut", "nil", "package", "range", "return",
    "select", "struct", "switch", "true", "false", "type", "var",
})


def mask_comments_and_strings(src: str) -> str:
    """Blank comment text and string-literal contents, preserving length."""
    out = list(src)
    n = len(src)
    i = 0
    while i < n:
        c = src[i]
        if c == '/' and i + 1 < n and src[i + 1] == '/':
            while i < n and src[i] != '\n':
                out[i] = ' '
                i += 1
        elif c == '/' and i + 1 < n and src[i + 1] == '*':
            out[i] = ' '
            out[i + 1] = ' '
            i += 2
            while i < n:
                if src[i] == '*' and i + 1 < n and src[i + 1] == '/':
                    out[i] = ' '
                    out[i + 1] = ' '
                    i += 2
                    break
                if src[i] != '\n':
                    out[i] = ' '
                i += 1
        elif c == '"' or c == '`' or c == "'":
            quote = c
            i += 1
            while i < n:
                if quote != '`' and src[i] == '\\' and i + 1 < n:
                    out[i] = ' '
                    out[i + 1] = ' '
                    i += 2
                    continue
                if src[i] == quote:
                    i += 1
                    break
                if src[i] != '\n':
                    out[i] = ' '
                i += 1
        else:
            i += 1
    return ''.join(out)


def _qualified_callee_before_paren(clean_src: str, open_idx: int):
    """Return the dotted/chained callee name immediately before clean_src[open_idx]=='('.

    Handles plain qualified calls (`mux.handle`) as well as chained method calls
    (`srv.mux().handle`). Returns None when the token before `(` is not a
    qualified (dotted) call expression.
    """
    k = open_idx - 1
    while k >= 0 and clean_src[k] in ' \t\n':
        k -= 1
    if k < 0 or not (clean_src[k].isalnum() or clean_src[k] == '_'):
        return None
    end = k
    # Walk backwards over identifier segments, dots, and balanced () / [] suffixes
    while k >= 0:
        c = clean_src[k]
        if c.isalnum() or c in '._':
            k -= 1
        elif c in ')]':
            close_ch = c
            open_ch = '(' if c == ')' else '['
            depth = 1
            k -= 1
            while k >= 0 and depth > 0:
                if clean_src[k] == close_ch:
                    depth += 1
                elif clean_src[k] == open_ch:
                    depth -= 1
                k -= 1
            if depth != 0:
                return None
        else:
            break
    callee = clean_src[k + 1:end + 1].strip()
    # Must contain at least one dot followed by a valid identifier segment and start with an identifier
    if '.' not in callee:
        return None
    if not re.match(r'^[a-zA-Z_]\w*', callee):
        return None
    if not re.search(r'\.[a-zA-Z_]\w*$', callee):
        return None
    return callee


def _extract_param_names(param_str: str) -> set:
    """Extract parameter identifier names from a closure parameter list."""
    names = set()
    # Split top-level comma-separated parameter entries
    parts = []
    depth = 0
    start = 0
    for idx, ch in enumerate(param_str):
        if ch in '([{':
            depth += 1
        elif ch in ')]}':
            depth -= 1
        elif ch == ',' and depth == 0:
            parts.append(param_str[start:idx].strip())
            start = idx + 1
    tail = param_str[start:].strip()
    if tail:
        parts.append(tail)

    for part in parts:
        # Handle `name Type`, `name: Type`, `mut name Type`, or bare `name` (shared-type list)
        toks = re.findall(r'[a-zA-Z_]\w*', part)
        if not toks:
            continue
        idx = 0
        if toks[0] == 'mut' and len(toks) > 1:
            idx = 1
        name = toks[idx]
        if name not in _KEYWORDS and name != '_':
            names.add(name)
    return names


def _extract_local_names(body: str) -> set:
    """Extract variable names declared locally inside a closure body."""
    locals_set = set()
    # Short variable declarations: `a := ...` or `a, b := ...`
    for m in re.finditer(r'(?<![\w.])([a-zA-Z_]\w*(?:\s*,\s*[a-zA-Z_]\w*)*)\s*:=', body):
        for ident in re.findall(r'[a-zA-Z_]\w*', m.group(1)):
            if ident not in _KEYWORDS and ident != '_':
                locals_set.add(ident)
    # `var x ...` and `let [mut] x ...`
    for m in re.finditer(r'\b(?:var|let)\s+(?:mut\s+)?([a-zA-Z_]\w*(?:\s*,\s*[a-zA-Z_]\w*)*)', body):
        for ident in re.findall(r'[a-zA-Z_]\w*', m.group(1)):
            if ident not in _KEYWORDS and ident != '_':
                locals_set.add(ident)
    return locals_set


def _find_closure_body_start(clean_src: str, after_params: int) -> int:
    """Find the opening `{` of a closure body, skipping optional return types."""
    n = len(clean_src)
    p = after_params
    depth = 0
    while p < n:
        c = clean_src[p]
        if c == '{' and depth == 0:
            return p
        if c in '([':
            depth += 1
        elif c in ')]':
            if depth == 0:
                return -1
            depth -= 1
        elif depth == 0 and c in '};=':
            return -1
        p += 1
    return -1


def find_escape_sites(src: str) -> list:
    """Find capture-write-at-foreign-call triples in .hy source."""
    clean_src = mask_comments_and_strings(src)
    triples = []

    # Lvalue root followed by optional .field / [index] chains and an assignment/inc/dec operator
    write_re = re.compile(
        r'(?<![\w.])([a-zA-Z_]\w*)'
        r'(?:\s*(?:\.[a-zA-Z_]\w*|\[[^\[\]\n]*\]))*'
        r'\s*(?:\+\+|--|<<=|>>=|&\^=|\+=|-=|\*=|/=|%=|&=|\|=|\^=|(?<![=!<>:])=(?!=))'
    )

    i = 0
    n = len(clean_src)
    while i < n:
        fn_idx = clean_src.find('fn', i)
        if fn_idx == -1:
            break
        if fn_idx > 0 and (clean_src[fn_idx - 1].isalnum() or clean_src[fn_idx - 1] == '_'):
            i = fn_idx + 2
            continue
        # Allow optional whitespace between `fn` and `(`
        p_open = fn_idx + 2
        if p_open < n and (clean_src[p_open].isalnum() or clean_src[p_open] == '_'):
            i = fn_idx + 2
            continue
        while p_open < n and clean_src[p_open] in ' \t\n':
            p_open += 1
        if p_open >= n or clean_src[p_open] != '(':
            i = fn_idx + 2
            continue

        # Match parameter list parens
        depth = 1
        j = p_open + 1
        while j < n and depth > 0:
            c = clean_src[j]
            if c == '(':
                depth += 1
            elif c == ')':
                depth -= 1
            j += 1
        if depth != 0:
            i = fn_idx + 2
            continue

        param_str = clean_src[p_open + 1:j - 1]
        body_start = _find_closure_body_start(clean_src, j)
        if body_start == -1:
            i = j
            continue

        body_depth = 1
        body_end = body_start + 1
        while body_end < n and body_depth > 0:
            c = clean_src[body_end]
            if c == '{':
                body_depth += 1
            elif c == '}':
                body_depth -= 1
            body_end += 1
        if body_depth != 0:
            i = j
            continue

        body = clean_src[body_start + 1:body_end - 1]
        bound_locals = _extract_param_names(param_str) | _extract_local_names(body)

        captures = set()
        for m in write_re.finditer(body):
            line_start = body.rfind('\n', 0, m.start()) + 1
            line_prefix = body[line_start:m.start()].lstrip()
            if re.match(r'^(?:var|let|const)\b', line_prefix):
                continue
            root = m.group(1)
            if root not in _KEYWORDS and root != '_' and root not in bound_locals:
                captures.add(root)

        foreign_call = None
        pos = fn_idx
        while True:
            before = clean_src[:pos]
            paren_depth = 0
            last_open = -1
            for k in range(len(before) - 1, -1, -1):
                c = before[k]
                if c == ')':
                    paren_depth += 1
                elif c == '(':
                    if paren_depth == 0:
                        last_open = k
                        break
                    paren_depth -= 1
            if last_open == -1:
                break
            callee = _qualified_callee_before_paren(clean_src, last_open)
            if callee:
                foreign_call = callee
            pos = last_open

        if captures and foreign_call:
            line_no = clean_src[:fn_idx].count('\n') + 1
            for cap in sorted(captures):
                triples.append({
                    'capture': cap,
                    'closure_line': line_no,
                    'foreign_call': foreign_call,
                })

        i = body_start + 1

    return triples


def main():
    if len(sys.argv) < 2:
        print("Usage: python escape_sites.py <file.hy>", file=sys.stderr)
        sys.exit(1)

    filepath = sys.argv[1]
    try:
        with open(filepath, 'r', encoding='utf-8') as f:
            src = f.read()
    except (OSError, UnicodeDecodeError) as exc:
        print(f"ERROR: cannot read {filepath}: {exc}", file=sys.stderr)
        sys.exit(2)

    triples = find_escape_sites(src)

    for t in triples:
        print(f"capture={t['capture']} closure_line={t['closure_line']} foreign_call={t['foreign_call']}")

    print(f"Total escape-with-write triples: {len(triples)}")

    if triples:
        sys.exit(0)
    else:
        sys.exit(1)


if __name__ == '__main__':
    main()
