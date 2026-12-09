use hy_diag::{Pos, Span};
use hy_syntax::{parse_file, Decl, Expr, LitKind, Stmt};

fn first_local_val_render(src: &str) -> String {
    let file = parse_file("rawstr.hy", src).expect("program should parse");
    for decl in &file.decls {
        if let Decl::Fn(f) = decl {
            if let Some(body) = &f.body {
                for stmt in &body.stmts {
                    if let Stmt::Local(local) = stmt {
                        if let Some(expr) = local.values.first() {
                            return expr.render();
                        }
                    }
                }
            }
        }
    }
    panic!("no local initializer stmt found in {src}");
}

#[test]
fn expr_render_preserves_backtick_raw_string_verbatim() {
    let rendered = first_local_val_render("fn main() {\n    p := `C:\\Users\\demo\\n`\n}\n");
    assert_eq!(
        rendered, "`C:\\Users\\demo\\n`",
        "RawStr should render as a verbatim backtick literal, not an escaped double-quoted string"
    );

    let direct = Expr::Lit {
        kind: LitKind::RawStr("line1\nline2\\t".to_string()),
        span: Span::point(Pos::new(1, 1)),
    };
    assert_eq!(direct.render(), "`line1\nline2\\t`");
}

#[test]
fn expr_render_keeps_cooked_string_double_quoted() {
    let rendered = first_local_val_render("fn main() {\n    s := \"hello\\nworld\"\n}\n");
    assert_eq!(rendered, "\"hello\\nworld\"");
}
