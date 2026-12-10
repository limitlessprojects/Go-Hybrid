"""W-1933 (#1933): Structured Go AST Emission + Self-Validation Gate."""

from __future__ import annotations
from dataclasses import dataclass
import re
from typing import List, Set, Tuple

_GO_IDENT_RE = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*$")
_VALID_STMT_KINDS = frozenset({"short_decl", "select_recv_case", "expr_call", "raw_invalid_tokens"})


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


def _has_line_break(text: str) -> bool:
    return "\n" in text or "\r" in text


def _valid_ident(name: str) -> bool:
    return bool(name and _GO_IDENT_RE.fullmatch(name))


def _emit_stmt(
    st: GoStmtNode,
    scope_decls: Set[str],
    indent: str,
    lines: List[str],
    case_bound_lhs: str | None = None,
) -> EmitValidationResult | None:
    span_tag = f"{st.hy_file}:{st.hy_line}"
    if not st.hy_file or _has_line_break(st.hy_file) or st.hy_line < 1:
        return EmitValidationResult(False, "W1933_ERR_INVALID_SPAN", "", span_tag)

    if st.kind not in _VALID_STMT_KINDS:
        return EmitValidationResult(False, "W1933_ERR_UNKNOWN_STMT_KIND", "", span_tag)

    if st.kind == "raw_invalid_tokens":
        return EmitValidationResult(False, "W1933_ERR_INVALID_AST_TOKEN_SEQ", "", span_tag)

    if st.kind == "short_decl":
        if not _valid_ident(st.lhs) or st.lhs == "_" or not st.rhs.strip() or _has_line_break(st.rhs):
            return EmitValidationResult(False, "W1933_ERR_INVALID_AST_TOKEN_SEQ", "", span_tag)
        if st.lhs in scope_decls:
            err_code = (
                "W1933_ERR_SELECT_ARM_REDECL_1769"
                if case_bound_lhs is not None and st.lhs == case_bound_lhs
                else "W1933_ERR_NO_NEW_VARS_SHORT_DECL"
            )
            return EmitValidationResult(False, err_code, "", span_tag)
        scope_decls.add(st.lhs)
        lines.append(f"{indent}//line {st.hy_file}:{st.hy_line}")
        lines.append(f"{indent}{st.lhs} := {st.rhs}")
        return None

    if st.kind == "select_recv_case":
        if not _valid_ident(st.lhs) or not st.rhs.strip() or _has_line_break(st.rhs):
            return EmitValidationResult(False, "W1933_ERR_INVALID_AST_TOKEN_SEQ", "", span_tag)
        lines.append(f"{indent}select {{")
        if st.wrap_case_block:
            # Structured emitter wraps arm body in explicit lexical block { ... } so #1769 shadows cleanly
            lines.append(f"{indent}case {st.lhs} := <-{st.rhs}: {{")
            inner_decls: Set[str] = set()
            for child in st.body:
                err = _emit_stmt(child, inner_decls, indent + "\t", lines)
                if err is not None:
                    return err
            lines.append(f"{indent}}}")
        else:
            # Unwrapped string-template emission (#1769 bug): case header and body share flat scope
            case_decls: Set[str] = {st.lhs}
            lines.append(f"{indent}case {st.lhs} := <-{st.rhs}:")
            for child in st.body:
                err = _emit_stmt(child, case_decls, indent + "\t", lines, case_bound_lhs=st.lhs)
                if err is not None:
                    return err
        lines.append(f"{indent}}}")
        return None

    # expr_call
    if not st.rhs.strip() or _has_line_break(st.rhs):
        return EmitValidationResult(False, "W1933_ERR_INVALID_AST_TOKEN_SEQ", "", span_tag)
    lines.append(f"{indent}//line {st.hy_file}:{st.hy_line}")
    lines.append(f"{indent}{st.rhs}")
    return None


def emit_and_validate_go_ast(pkg_name: str, fn_name: str, stmts: List[GoStmtNode]) -> EmitValidationResult:
    """Emit structured Go AST nodes and run the pre-write syntax & lexical-scope gate."""
    origin_span = f"{stmts[0].hy_file}:{stmts[0].hy_line}" if stmts else "main.hy:1"
    if not _valid_ident(pkg_name) or pkg_name == "_" or not _valid_ident(fn_name) or fn_name == "_":
        return EmitValidationResult(False, "W1933_ERR_INVALID_HEADER_IDENT", "", origin_span)

    lines = [f"package {pkg_name}", "", f"func {fn_name}() {{"]
    outer_decls: Set[str] = set()

    for st in stmts:
        err = _emit_stmt(st, outer_decls, "\t", lines)
        if err is not None:
            return err

    lines.append("}")
    return EmitValidationResult(True, "OK", "\n".join(lines), origin_span)
