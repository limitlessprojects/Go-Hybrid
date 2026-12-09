"""W-1933 (#1933): Structured Go AST Emission + Self-Validation Gate."""

from __future__ import annotations
from dataclasses import dataclass
import re
from typing import List, Set, Tuple

_GO_IDENT_RE = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*$")
_GO_KEYWORDS = frozenset({
    "break", "case", "chan", "const", "continue", "default", "defer", "else",
    "fallthrough", "for", "func", "go", "goto", "if", "import", "interface",
    "map", "package", "range", "return", "select", "struct", "switch", "type",
    "var",
})


@dataclass(frozen=True)
class GoStmtNode:
    kind: str  # "short_decl" | "select_recv_case" | "expr_call" | "raw_invalid_tokens"
    lhs: str = ""
    rhs: str = ""
    body: Tuple["GoStmtNode", ...] = ()
    hy_file: str = "main.hy"
    hy_line: int = 1
    wrap_case_block: bool = True


@dataclass(frozen=True)
class EmitValidationResult:
    valid: bool
    code: str
    emitted_go: str
    origin_hy_span: str


def _is_valid_go_ident(name: str, *, allow_blank: bool = False) -> bool:
    if not isinstance(name, str) or not _GO_IDENT_RE.match(name):
        return False
    if name in _GO_KEYWORDS:
        return False
    if not allow_blank and name == "_":
        return False
    return True


def _validate_span(st: GoStmtNode) -> str | None:
    if (
        not isinstance(st.hy_file, str)
        or not st.hy_file
        or "\n" in st.hy_file
        or "\r" in st.hy_file
        or isinstance(st.hy_line, bool)
        or not isinstance(st.hy_line, int)
        or st.hy_line < 1
    ):
        return None
    return f"{st.hy_file}:{st.hy_line}"


def emit_and_validate_go_ast(pkg_name: str, fn_name: str, stmts: List[GoStmtNode]) -> EmitValidationResult:
    """Emit structured Go AST nodes and run the pre-write syntax & lexical-scope gate."""
    if not _is_valid_go_ident(pkg_name) or not _is_valid_go_ident(fn_name):
        return EmitValidationResult(False, "W1933_ERR_INVALID_IDENT", "", "main.hy:1")

    lines = [f"package {pkg_name}", "", f"func {fn_name}() {{"]
    outer_decls: Set[str] = set()

    for st in stmts:
        span_tag = _validate_span(st)
        if span_tag is None:
            return EmitValidationResult(False, "W1933_ERR_INVALID_SPAN", "", "")
        if st.kind == "raw_invalid_tokens":
            return EmitValidationResult(False, "W1933_ERR_INVALID_AST_TOKEN_SEQ", "", span_tag)

        if st.kind == "short_decl":
            if not _is_valid_go_ident(st.lhs):
                return EmitValidationResult(False, "W1933_ERR_INVALID_IDENT", "", span_tag)
            if st.lhs in outer_decls:
                return EmitValidationResult(False, "W1933_ERR_NO_NEW_VARS_SHORT_DECL", "", span_tag)
            outer_decls.add(st.lhs)
            lines.append(f"\t//line {span_tag}")
            lines.append(f"\t{st.lhs} := {st.rhs}")

        elif st.kind == "select_recv_case":
            if not _is_valid_go_ident(st.lhs):
                return EmitValidationResult(False, "W1933_ERR_INVALID_IDENT", "", span_tag)
            lines.append("\tselect {")
            if st.wrap_case_block:
                # Structured emitter wraps arm body in explicit lexical block { ... } so #1769 shadows cleanly
                lines.append(f"\tcase {st.lhs} := <-{st.rhs}: {{")
                inner_decls: Set[str] = set()
                for child in st.body:
                    child_span = _validate_span(child)
                    if child_span is None:
                        return EmitValidationResult(False, "W1933_ERR_INVALID_SPAN", "", "")
                    if child.kind == "raw_invalid_tokens":
                        return EmitValidationResult(False, "W1933_ERR_INVALID_AST_TOKEN_SEQ", "", child_span)
                    if child.kind == "short_decl":
                        if not _is_valid_go_ident(child.lhs):
                            return EmitValidationResult(False, "W1933_ERR_INVALID_IDENT", "", child_span)
                        if child.lhs in inner_decls:
                            return EmitValidationResult(
                                False, "W1933_ERR_NO_NEW_VARS_SHORT_DECL", "", child_span
                            )
                        inner_decls.add(child.lhs)
                        lines.append(f"\t\t//line {child_span}")
                        lines.append(f"\t\t{child.lhs} := {child.rhs}")
                    elif child.kind == "expr_call":
                        lines.append(f"\t\t//line {child_span}")
                        lines.append(f"\t\t{child.rhs}")
                    else:
                        return EmitValidationResult(False, "W1933_ERR_UNKNOWN_STMT_KIND", "", child_span)
                lines.append("\t}")
            else:
                # Unwrapped string-template emission (#1769 bug): case header and body share flat scope
                case_decls = {st.lhs}
                lines.append(f"\tcase {st.lhs} := <-{st.rhs}:")
                for child in st.body:
                    child_span = _validate_span(child)
                    if child_span is None:
                        return EmitValidationResult(False, "W1933_ERR_INVALID_SPAN", "", "")
                    if child.kind == "raw_invalid_tokens":
                        return EmitValidationResult(False, "W1933_ERR_INVALID_AST_TOKEN_SEQ", "", child_span)
                    if child.kind == "short_decl":
                        if not _is_valid_go_ident(child.lhs):
                            return EmitValidationResult(False, "W1933_ERR_INVALID_IDENT", "", child_span)
                        if child.lhs == st.lhs:
                            return EmitValidationResult(
                                False,
                                "W1933_ERR_SELECT_ARM_REDECL_1769",
                                "",
                                child_span,
                            )
                        if child.lhs in case_decls:
                            return EmitValidationResult(
                                False,
                                "W1933_ERR_NO_NEW_VARS_SHORT_DECL",
                                "",
                                child_span,
                            )
                        case_decls.add(child.lhs)
                        lines.append(f"\t\t//line {child_span}")
                        lines.append(f"\t\t{child.lhs} := {child.rhs}")
                    elif child.kind == "expr_call":
                        lines.append(f"\t\t//line {child_span}")
                        lines.append(f"\t\t{child.rhs}")
                    else:
                        return EmitValidationResult(False, "W1933_ERR_UNKNOWN_STMT_KIND", "", child_span)
            lines.append("\t}")

        elif st.kind == "expr_call":
            lines.append(f"\t//line {span_tag}")
            lines.append(f"\t{st.rhs}")

        else:
            return EmitValidationResult(False, "W1933_ERR_UNKNOWN_STMT_KIND", "", span_tag)

    lines.append("}")
    return EmitValidationResult(True, "OK", "\n".join(lines), f"{stmts[0].hy_file}:1" if stmts else "main.hy:1")
