//! Issue #5630: Opt-in cross-architecture (32-bit vs 64-bit Go) integer parity contract.
//!
//! Certifies loop-free, side-effect-free exported functions with fixed-width integer
//! parameters by combining:
//! 1. Concrete bit-vector counterexample search over boundary/branch-derived values, and
//! 2. Path-sensitive interval refinement proving `int`/`uint` intermediates never leave
//!    32-bit representable bounds `[i32::MIN, i32::MAX]` / `[0, u32::MAX]`.
//!
//! Fail-closed: unsupported constructs, solver timeouts, or inconclusive interval proofs
//! leave the export `Uncertified` rather than falsely certifying a divergent function.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use hy_syntax::{
    AssignOp, BinOp, Block, Expr, File, FnDecl, LitKind, PlaceKind, Stmt, TypeExpr, UnOp,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arch {
    Bit32,
    Bit64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntTy {
    I8,
    I16,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
    Int,
    Uint,
    Bool,
}

impl IntTy {
    pub fn from_type_expr(ty: &TypeExpr) -> Option<Self> {
        let TypeExpr::Named { name, .. } = ty else {
            return None;
        };
        Self::from_name(name)
    }

    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "int8" | "i8" => Some(Self::I8),
            "int16" | "i16" => Some(Self::I16),
            "int32" | "i32" => Some(Self::I32),
            "int64" | "i64" => Some(Self::I64),
            "uint8" | "u8" | "byte" => Some(Self::U8),
            "uint16" | "u16" => Some(Self::U16),
            "uint32" | "u32" => Some(Self::U32),
            "uint64" | "u64" => Some(Self::U64),
            "int" => Some(Self::Int),
            "uint" => Some(Self::Uint),
            "bool" => Some(Self::Bool),
            _ => None,
        }
    }

    pub fn is_fixed_width_interface(self) -> bool {
        !matches!(self, Self::Int | Self::Uint)
    }

    pub fn is_signed(self) -> bool {
        matches!(
            self,
            Self::I8 | Self::I16 | Self::I32 | Self::I64 | Self::Int
        )
    }

    pub fn bits(self, arch: Arch) -> u32 {
        match self {
            Self::I8 | Self::U8 => 8,
            Self::I16 | Self::U16 => 16,
            Self::I32 | Self::U32 => 32,
            Self::I64 | Self::U64 => 64,
            Self::Int | Self::Uint => match arch {
                Arch::Bit32 => 32,
                Arch::Bit64 => 64,
            },
            Self::Bool => 1,
        }
    }

    pub fn bounds(self, arch: Arch) -> (i128, i128) {
        match (self.is_signed(), self.bits(arch)) {
            (_, 1) => (0, 1),
            (true, 8) => (i8::MIN as i128, i8::MAX as i128),
            (true, 16) => (i16::MIN as i128, i16::MAX as i128),
            (true, 32) => (i32::MIN as i128, i32::MAX as i128),
            (true, 64) => (i64::MIN as i128, i64::MAX as i128),
            (false, 8) => (0, u8::MAX as i128),
            (false, 16) => (0, u16::MAX as i128),
            (false, 32) => (0, u32::MAX as i128),
            (false, 64) => (0, u64::MAX as i128),
            _ => (i64::MIN as i128, i64::MAX as i128),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Val {
    Int(IntTy, i128),
    Bool(bool),
}

impl Val {
    fn as_i128(self) -> Option<i128> {
        match self {
            Self::Int(_, v) => Some(v),
            Self::Bool(_) => None,
        }
    }

    fn as_bool(self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(b),
            Self::Int(_, _) => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecOutcome {
    Return(Vec<Val>),
    Panic(&'static str),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParityVerdict {
    Certified,
    Diverges {
        counterexample: Vec<(String, i128)>,
        outcome_32: ExecOutcome,
        outcome_64: ExecOutcome,
    },
    Uncertified {
        reason: String,
    },
}

#[derive(Debug, Clone)]
pub struct ExportParityReport {
    pub fn_name: String,
    pub verdict: ParityVerdict,
}

#[derive(Debug, Clone)]
struct ParamSpec {
    name: String,
    ty: IntTy,
}

#[derive(Debug, Clone)]
struct ParsedFn {
    params: Vec<ParamSpec>,
    ret_tys: Vec<IntTy>,
    body: Block,
}

fn validate_export(f: &FnDecl) -> Result<ParsedFn, String> {
    if f.receiver.is_some() || !f.type_params.is_empty() {
        return Err("methods and generic exports are outside the parity subset".into());
    }
    let Some(body) = f.body.clone() else {
        return Err("declaration has no body".into());
    };
    if f.results.is_empty() {
        return Err("export has no return values".into());
    }
    let mut params = Vec::with_capacity(f.params.len());
    for p in &f.params {
        let Some(ty) = IntTy::from_type_expr(&p.ty) else {
            return Err(format!("unsupported parameter type on `{}`", p.name));
        };
        if !ty.is_fixed_width_interface() {
            return Err(format!(
                "parameter `{}` uses native-width `int`/`uint` instead of fixed-width interface",
                p.name
            ));
        }
        params.push(ParamSpec {
            name: p.name.clone(),
            ty,
        });
    }
    let mut ret_tys = Vec::with_capacity(f.results.len());
    for r in &f.results {
        let Some(ty) = IntTy::from_type_expr(&r.ty) else {
            return Err("unsupported return type".into());
        };
        ret_tys.push(ty);
    }
    validate_block(&body)?;
    Ok(ParsedFn {
        params,
        ret_tys,
        body,
    })
}

fn validate_block(block: &Block) -> Result<(), String> {
    for stmt in &block.stmts {
        validate_stmt(stmt)?;
    }
    Ok(())
}

fn validate_stmt(stmt: &Stmt) -> Result<(), String> {
    match stmt {
        Stmt::Local(loc) => {
            if loc.names.len() != 1 || loc.values.len() > 1 {
                return Err("multi-value locals are outside the parity subset".into());
            }
            if let Some(ty) = &loc.ty {
                if IntTy::from_type_expr(ty).is_none() {
                    return Err("unsupported local variable type".into());
                }
            }
            for v in &loc.values {
                validate_expr(v)?;
            }
            Ok(())
        }
        Stmt::Assign {
            targets, values, ..
        } => {
            if targets.len() != 1 || values.len() > 1 {
                return Err("multi-target assignments are outside the parity subset".into());
            }
            if !matches!(targets[0].kind, PlaceKind::Ident(_)) {
                return Err("memory/indexed place writes are outside the parity subset".into());
            }
            for v in values {
                validate_expr(v)?;
            }
            Ok(())
        }
        Stmt::If {
            init,
            cond,
            then,
            otherwise,
            ..
        } => {
            if init.is_some() {
                return Err("if-init statements are outside the parity subset".into());
            }
            validate_expr(cond)?;
            validate_block(then)?;
            if let Some(alt) = otherwise {
                validate_stmt(alt)?;
            }
            Ok(())
        }
        Stmt::Return { values, .. } => {
            for v in values {
                validate_expr(v)?;
            }
            Ok(())
        }
        Stmt::Block { block: b, .. } => validate_block(b),
        Stmt::For { .. } => Err("loops are outside the initial parity subset".into()),
        _ => Err("unsupported statement (foreign call, concurrency, or effect)".into()),
    }
}

fn validate_expr(expr: &Expr) -> Result<(), String> {
    match expr {
        Expr::Paren { inner, .. } => validate_expr(inner),
        Expr::Ident { .. } => Ok(()),
        Expr::Lit { kind, .. } => match kind {
            LitKind::Int(_) | LitKind::Bool(_) => Ok(()),
            _ => Err("non-integer/non-bool literal is outside the parity subset".into()),
        },
        Expr::Unary { op, operand, .. } => match op {
            UnOp::Neg | UnOp::Not => validate_expr(operand),
            UnOp::Addr => Err("address-of is outside the parity subset".into()),
        },
        Expr::Binary { lhs, rhs, .. } => {
            validate_expr(lhs)?;
            validate_expr(rhs)
        }
        Expr::Call { callee, args, .. } => {
            if args.len() != 1 {
                return Err("function calls are outside the parity subset".into());
            }
            let Expr::Ident { name, .. } = callee.as_ref() else {
                return Err("foreign/method calls are outside the parity subset".into());
            };
            let is_conv = matches!(
                name.as_str(),
                "int" | "int8" | "int16" | "int32" | "int64" | "uint" | "uint8" | "uint16"
                    | "uint32" | "uint64" | "i8" | "i16" | "i32" | "i64" | "u8" | "u16" | "u32"
                    | "u64"
            );
            if !is_conv {
                return Err(format!("call to `{name}` is outside the parity subset"));
            }
            validate_expr(&args[0].value)
        }
        _ => Err("unsupported expression in parity subset".into()),
    }
}

fn wrap_to_type(v: i128, ty: IntTy, arch: Arch) -> i128 {
    let bits = ty.bits(arch);
    if bits == 1 {
        return if v != 0 { 1 } else { 0 };
    }
    let mask = if bits == 64 {
        u64::MAX as u128
    } else {
        (1u128 << bits) - 1
    };
    let raw = (v as u128) & mask;
    if ty.is_signed() {
        let sign_bit = 1u128 << (bits - 1);
        if (raw & sign_bit) != 0 {
            let ext = !mask;
            (raw | ext) as i128
        } else {
            raw as i128
        }
    } else {
        raw as i128
    }
}

fn parse_int_lit(s: &str) -> Option<i128> {
    let clean = s.replace('_', "");
    if let Some(hex) = clean.strip_prefix("0x").or_else(|| clean.strip_prefix("0X")) {
        i128::from_str_radix(hex, 16).ok()
    } else if let Some(bin) = clean.strip_prefix("0b").or_else(|| clean.strip_prefix("0B")) {
        i128::from_str_radix(bin, 2).ok()
    } else if let Some(oct) = clean.strip_prefix("0o").or_else(|| clean.strip_prefix("0O")) {
        i128::from_str_radix(oct, 8).ok()
    } else {
        clean.parse::<i128>().ok()
    }
}

enum StmtFlow {
    Next,
    Return(Vec<Val>),
    Panic(&'static str),
}

pub fn eval_fn_for_arch(f: &FnDecl, inputs: &[i128], arch: Arch) -> Result<ExecOutcome, String> {
    let parsed = validate_export(f)?;
    eval_parsed_fn(&parsed, inputs, arch)
}

fn eval_parsed_fn(
    parsed: &ParsedFn,
    inputs: &[i128],
    arch: Arch,
) -> Result<ExecOutcome, String> {
    let mut env: BTreeMap<String, Val> = BTreeMap::new();
    for (p, &v) in parsed.params.iter().zip(inputs.iter()) {
        let val = if p.ty == IntTy::Bool {
            Val::Bool(v != 0)
        } else {
            Val::Int(p.ty, wrap_to_type(v, p.ty, arch))
        };
        env.insert(p.name.clone(), val);
    }
    match eval_block(&parsed.body, &mut env, &parsed.ret_tys, arch)? {
        StmtFlow::Return(vals) => Ok(ExecOutcome::Return(vals)),
        StmtFlow::Panic(msg) => Ok(ExecOutcome::Panic(msg)),
        StmtFlow::Next => Err("function ended without return".into()),
    }
}

fn eval_block(
    block: &Block,
    env: &mut BTreeMap<String, Val>,
    ret_tys: &[IntTy],
    arch: Arch,
) -> Result<StmtFlow, String> {
    for stmt in &block.stmts {
        match eval_stmt(stmt, env, ret_tys, arch)? {
            StmtFlow::Next => {}
            stop => return Ok(stop),
        }
    }
    Ok(StmtFlow::Next)
}

fn eval_stmt(
    stmt: &Stmt,
    env: &mut BTreeMap<String, Val>,
    ret_tys: &[IntTy],
    arch: Arch,
) -> Result<StmtFlow, String> {
    match stmt {
        Stmt::Local(loc) => {
            let name = &loc.names[0];
            let explicit_ty = loc.ty.as_ref().and_then(IntTy::from_type_expr);
            let val = if loc.values.is_empty() {
                match explicit_ty {
                    Some(IntTy::Bool) => Val::Bool(false),
                    Some(t) => Val::Int(t, 0),
                    None => return Err("untyped var without initializer".into()),
                }
            } else {
                let raw = match eval_expr(&loc.values[0], env, explicit_ty, arch)? {
                    Ok(v) => v,
                    Err(panic_msg) => return Ok(StmtFlow::Panic(panic_msg)),
                };
                coerce_val(raw, explicit_ty, arch)
            };
            env.insert(name.clone(), val);
            Ok(StmtFlow::Next)
        }
        Stmt::Assign {
            targets,
            op,
            values,
            ..
        } => {
            let PlaceKind::Ident(name) = &targets[0].kind else {
                return Err("unsupported assign target".into());
            };
            let cur = *env
                .get(name)
                .ok_or_else(|| format!("undefined local `{name}`"))?;
            let Val::Int(lhs_ty, lhs_val) = cur else {
                if *op == AssignOp::Assign {
                    let rhs = match eval_expr(&values[0], env, Some(IntTy::Bool), arch)? {
                        Ok(v) => v,
                        Err(msg) => return Ok(StmtFlow::Panic(msg)),
                    };
                    env.insert(name.clone(), rhs);
                    return Ok(StmtFlow::Next);
                }
                return Err("non-integer compound assignment".into());
            };
            let new_val = match op {
                AssignOp::Inc => wrap_to_type(lhs_val + 1, lhs_ty, arch),
                AssignOp::Dec => wrap_to_type(lhs_val - 1, lhs_ty, arch),
                AssignOp::Assign => {
                    let rhs = match eval_expr(&values[0], env, Some(lhs_ty), arch)? {
                        Ok(v) => v,
                        Err(msg) => return Ok(StmtFlow::Panic(msg)),
                    };
                    match rhs {
                        Val::Int(_, rv) => wrap_to_type(rv, lhs_ty, arch),
                        Val::Bool(_) => return Err("bool assigned to int".into()),
                    }
                }
                _ => {
                    let rhs = match eval_expr(&values[0], env, Some(lhs_ty), arch)? {
                        Ok(v) => v,
                        Err(msg) => return Ok(StmtFlow::Panic(msg)),
                    };
                    let rv = rhs.as_i128().ok_or("expected integer rhs")?;
                    let bin = match op {
                        AssignOp::AddAssign => BinOp::Add,
                        AssignOp::SubAssign => BinOp::Sub,
                        AssignOp::MulAssign => BinOp::Mul,
                        AssignOp::DivAssign => BinOp::Div,
                        AssignOp::ModAssign => BinOp::Mod,
                        AssignOp::BitOrAssign => BinOp::BitOr,
                        AssignOp::BitAndAssign => BinOp::BitAnd,
                        AssignOp::BitXorAssign => BinOp::BitXor,
                        AssignOp::ShlAssign => BinOp::Shl,
                        AssignOp::ShrAssign => BinOp::Shr,
                        _ => return Err("unsupported assign op".into()),
                    };
                    match eval_bin_int(bin, lhs_ty, lhs_val, rv, arch)? {
                        Ok(v) => v,
                        Err(msg) => return Ok(StmtFlow::Panic(msg)),
                    }
                }
            };
            env.insert(name.clone(), Val::Int(lhs_ty, new_val));
            Ok(StmtFlow::Next)
        }
        Stmt::If {
            cond,
            then,
            otherwise,
            ..
        } => {
            let cond_val = match eval_expr(cond, env, Some(IntTy::Bool), arch)? {
                Ok(v) => v,
                Err(msg) => return Ok(StmtFlow::Panic(msg)),
            };
            if cond_val.as_bool().ok_or("if cond must be bool")? {
                eval_block(then, env, ret_tys, arch)
            } else if let Some(alt) = otherwise {
                eval_stmt(alt, env, ret_tys, arch)
            } else {
                Ok(StmtFlow::Next)
            }
        }
        Stmt::Return { values, .. } => {
            if values.len() != ret_tys.len() {
                return Err("return arity mismatch".into());
            }
            let mut out = Vec::with_capacity(values.len());
            for (expr, &rty) in values.iter().zip(ret_tys.iter()) {
                let v = match eval_expr(expr, env, Some(rty), arch)? {
                    Ok(v) => coerce_val(v, Some(rty), arch),
                    Err(msg) => return Ok(StmtFlow::Panic(msg)),
                };
                out.push(v);
            }
            Ok(StmtFlow::Return(out))
        }
        Stmt::Block { block: b, .. } => eval_block(b, env, ret_tys, arch),
        _ => Err("unsupported stmt".into()),
    }
}

fn coerce_val(v: Val, target: Option<IntTy>, arch: Arch) -> Val {
    match (v, target) {
        (Val::Int(_, n), Some(t)) if t != IntTy::Bool => Val::Int(t, wrap_to_type(n, t, arch)),
        _ => v,
    }
}

fn infer_expr_ty(expr: &Expr, env: &BTreeMap<String, Val>, hint: Option<IntTy>) -> Option<IntTy> {
    match expr {
        Expr::Paren { inner, .. } => infer_expr_ty(inner, env, hint),
        Expr::Ident { name, .. } => env.get(name).map(|v| match v {
            Val::Int(t, _) => *t,
            Val::Bool(_) => IntTy::Bool,
        }),
        Expr::Lit { kind: LitKind::Bool(_), .. } => Some(IntTy::Bool),
        Expr::Lit { kind: LitKind::Int(_), .. } => Some(hint.unwrap_or(IntTy::Int)),
        Expr::Unary { op: UnOp::Not, .. } => Some(IntTy::Bool),
        Expr::Unary { op: UnOp::Neg, operand, .. } => infer_expr_ty(operand, env, hint),
        Expr::Binary { op, lhs, rhs, .. } => match op {
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::And
            | BinOp::Or => Some(IntTy::Bool),
            BinOp::Shl | BinOp::Shr => infer_expr_ty(lhs, env, hint),
            _ => infer_expr_ty(lhs, env, None)
                .or_else(|| infer_expr_ty(rhs, env, None))
                .or(hint)
                .or(Some(IntTy::Int)),
        },
        Expr::Call { callee, .. } => {
            if let Expr::Ident { name, .. } = callee.as_ref() {
                IntTy::from_name(name)
            } else {
                None
            }
        }
        _ => None,
    }
}

fn eval_expr(
    expr: &Expr,
    env: &BTreeMap<String, Val>,
    hint: Option<IntTy>,
    arch: Arch,
) -> Result<Result<Val, &'static str>, String> {
    match expr {
        Expr::Paren { inner, .. } => eval_expr(inner, env, hint, arch),
        Expr::Ident { name, .. } => env
            .get(name)
            .copied()
            .map(Ok)
            .ok_or_else(|| format!("undefined `{name}`")),
        Expr::Lit { kind, .. } => match kind {
            LitKind::Bool(b) => Ok(Ok(Val::Bool(*b))),
            LitKind::Int(s) => {
                let v = parse_int_lit(s).ok_or("bad int literal")?;
                let ty = hint.unwrap_or(IntTy::Int);
                Ok(Ok(Val::Int(ty, wrap_to_type(v, ty, arch))))
            }
            _ => Err("unsupported literal".into()),
        },
        Expr::Unary { op, operand, .. } => match op {
            UnOp::Not => match eval_expr(operand, env, Some(IntTy::Bool), arch)? {
                Ok(v) => Ok(Ok(Val::Bool(!v.as_bool().ok_or("not expects bool")?))),
                Err(p) => Ok(Err(p)),
            },
            UnOp::Neg => {
                let ty = infer_expr_ty(operand, env, hint).unwrap_or(IntTy::Int);
                match eval_expr(operand, env, Some(ty), arch)? {
                    Ok(v) => {
                        let n = v.as_i128().ok_or("neg expects int")?;
                        Ok(Ok(Val::Int(ty, wrap_to_type(-n, ty, arch))))
                    }
                    Err(p) => Ok(Err(p)),
                }
            }
            UnOp::Addr => Err("addr unsupported".into()),
        },
        Expr::Binary { op, lhs, rhs, .. } => match op {
            BinOp::And => {
                let lv = match eval_expr(lhs, env, Some(IntTy::Bool), arch)? {
                    Ok(v) => v.as_bool().ok_or("and expects bool")?,
                    Err(p) => return Ok(Err(p)),
                };
                if !lv {
                    return Ok(Ok(Val::Bool(false)));
                }
                match eval_expr(rhs, env, Some(IntTy::Bool), arch)? {
                    Ok(v) => Ok(Ok(Val::Bool(v.as_bool().ok_or("and expects bool")?))),
                    Err(p) => Ok(Err(p)),
                }
            }
            BinOp::Or => {
                let lv = match eval_expr(lhs, env, Some(IntTy::Bool), arch)? {
                    Ok(v) => v.as_bool().ok_or("or expects bool")?,
                    Err(p) => return Ok(Err(p)),
                };
                if lv {
                    return Ok(Ok(Val::Bool(true)));
                }
                match eval_expr(rhs, env, Some(IntTy::Bool), arch)? {
                    Ok(v) => Ok(Ok(Val::Bool(v.as_bool().ok_or("or expects bool")?))),
                    Err(p) => Ok(Err(p)),
                }
            }
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                let cmp_ty = infer_expr_ty(lhs, env, None)
                    .or_else(|| infer_expr_ty(rhs, env, None))
                    .unwrap_or(IntTy::Int);
                let lv = match eval_expr(lhs, env, Some(cmp_ty), arch)? {
                    Ok(v) => v,
                    Err(p) => return Ok(Err(p)),
                };
                let rv = match eval_expr(rhs, env, Some(cmp_ty), arch)? {
                    Ok(v) => v,
                    Err(p) => return Ok(Err(p)),
                };
                let res = match (lv, rv) {
                    (Val::Bool(a), Val::Bool(b)) => match op {
                        BinOp::Eq => a == b,
                        BinOp::Ne => a != b,
                        _ => return Err("ordered cmp on bool".into()),
                    },
                    (Val::Int(_, a), Val::Int(_, b)) => match op {
                        BinOp::Eq => a == b,
                        BinOp::Ne => a != b,
                        BinOp::Lt => a < b,
                        BinOp::Le => a <= b,
                        BinOp::Gt => a > b,
                        BinOp::Ge => a >= b,
                        _ => unreachable!(),
                    },
                    _ => return Err("mismatched comparison operands".into()),
                };
                Ok(Ok(Val::Bool(res)))
            }
            BinOp::Shl | BinOp::Shr => {
                let lty = infer_expr_ty(lhs, env, hint).unwrap_or(IntTy::Int);
                let lv = match eval_expr(lhs, env, Some(lty), arch)? {
                    Ok(v) => v.as_i128().ok_or("shift lhs int")?,
                    Err(p) => return Ok(Err(p)),
                };
                let rty = infer_expr_ty(rhs, env, Some(IntTy::Int)).unwrap_or(IntTy::Int);
                let rv = match eval_expr(rhs, env, Some(rty), arch)? {
                    Ok(v) => v.as_i128().ok_or("shift rhs int")?,
                    Err(p) => return Ok(Err(p)),
                };
                match eval_bin_int(*op, lty, lv, rv, arch)? {
                    Ok(v) => Ok(Ok(Val::Int(lty, v))),
                    Err(p) => Ok(Err(p)),
                }
            }
            _ => {
                let op_ty = infer_expr_ty(lhs, env, None)
                    .or_else(|| infer_expr_ty(rhs, env, None))
                    .or(hint)
                    .unwrap_or(IntTy::Int);
                let lv = match eval_expr(lhs, env, Some(op_ty), arch)? {
                    Ok(v) => v.as_i128().ok_or("arith lhs int")?,
                    Err(p) => return Ok(Err(p)),
                };
                let rv = match eval_expr(rhs, env, Some(op_ty), arch)? {
                    Ok(v) => v.as_i128().ok_or("arith rhs int")?,
                    Err(p) => return Ok(Err(p)),
                };
                match eval_bin_int(*op, op_ty, lv, rv, arch)? {
                    Ok(v) => Ok(Ok(Val::Int(op_ty, v))),
                    Err(p) => Ok(Err(p)),
                }
            }
        },
        Expr::Call { callee, args, .. } => {
            let Expr::Ident { name, .. } = callee.as_ref() else {
                return Err("non-ident call".into());
            };
            let target_ty = IntTy::from_name(name).ok_or("unsupported conversion")?;
            let arg_ty = infer_expr_ty(&args[0].value, env, Some(target_ty));
            match eval_expr(&args[0].value, env, arg_ty, arch)? {
                Ok(Val::Int(_, v)) => Ok(Ok(Val::Int(target_ty, wrap_to_type(v, target_ty, arch)))),
                Ok(Val::Bool(_)) => Err("bool conversion unsupported".into()),
                Err(p) => Ok(Err(p)),
            }
        }
        _ => Err("unsupported expr".into()),
    }
}

fn eval_bin_int(
    op: BinOp,
    ty: IntTy,
    lhs: i128,
    rhs: i128,
    arch: Arch,
) -> Result<Result<i128, &'static str>, String> {
    let res = match op {
        BinOp::Add => wrap_to_type(lhs + rhs, ty, arch),
        BinOp::Sub => wrap_to_type(lhs - rhs, ty, arch),
        BinOp::Mul => wrap_to_type(lhs * rhs, ty, arch),
        BinOp::Div => {
            if rhs == 0 {
                return Ok(Err("runtime error: integer divide by zero"));
            }
            let (min_v, _) = ty.bounds(arch);
            if ty.is_signed() && lhs == min_v && rhs == -1 {
                min_v
            } else {
                wrap_to_type(lhs / rhs, ty, arch)
            }
        }
        BinOp::Mod => {
            if rhs == 0 {
                return Ok(Err("runtime error: integer divide by zero"));
            }
            let (min_v, _) = ty.bounds(arch);
            if ty.is_signed() && lhs == min_v && rhs == -1 {
                0
            } else {
                wrap_to_type(lhs % rhs, ty, arch)
            }
        }
        BinOp::BitOr => wrap_to_type(lhs | rhs, ty, arch),
        BinOp::BitAnd => wrap_to_type(lhs & rhs, ty, arch),
        BinOp::BitXor => wrap_to_type(lhs ^ rhs, ty, arch),
        BinOp::Shl => {
            if rhs < 0 {
                return Ok(Err("runtime error: negative shift amount"));
            }
            let bits = ty.bits(arch) as i128;
            if rhs >= bits {
                0
            } else {
                wrap_to_type(lhs << (rhs as u32), ty, arch)
            }
        }
        BinOp::Shr => {
            if rhs < 0 {
                return Ok(Err("runtime error: negative shift amount"));
            }
            let bits = ty.bits(arch) as i128;
            if rhs >= bits {
                if ty.is_signed() && lhs < 0 {
                    -1
                } else {
                    0
                }
            } else {
                wrap_to_type(lhs >> (rhs as u32), ty, arch)
            }
        }
        _ => return Err("unsupported binary op".into()),
    };
    Ok(Ok(res))
}

fn collect_constants(block: &Block, out: &mut Vec<i128>) {
    for stmt in &block.stmts {
        collect_constants_stmt(stmt, out);
    }
}

fn collect_constants_stmt(stmt: &Stmt, out: &mut Vec<i128>) {
    match stmt {
        Stmt::Local(l) => {
            for e in &l.values {
                collect_constants_expr(e, out);
            }
        }
        Stmt::Assign { values, .. } => {
            for e in values {
                collect_constants_expr(e, out);
            }
        }
        Stmt::If {
            cond,
            then,
            otherwise,
            ..
        } => {
            collect_constants_expr(cond, out);
            collect_constants(then, out);
            if let Some(alt) = otherwise {
                collect_constants_stmt(alt, out);
            }
        }
        Stmt::Return { values, .. } => {
            for e in values {
                collect_constants_expr(e, out);
            }
        }
        Stmt::Block { block: b, .. } => collect_constants(b, out),
        _ => {}
    }
}

fn collect_constants_expr(expr: &Expr, out: &mut Vec<i128>) {
    match expr {
        Expr::Paren { inner, .. } | Expr::Unary { operand: inner, .. } => {
            collect_constants_expr(inner, out)
        }
        Expr::Lit {
            kind: LitKind::Int(s),
            ..
        } => {
            if let Some(v) = parse_int_lit(s) {
                for delta in [-1, 0, 1] {
                    out.push(v.saturating_add(delta));
                }
            }
        }
        Expr::Binary { lhs, rhs, .. } => {
            collect_constants_expr(lhs, out);
            collect_constants_expr(rhs, out);
        }
        Expr::Call { args, .. } => {
            for a in args {
                collect_constants_expr(&a.value, out);
            }
        }
        _ => {}
    }
}

fn candidate_values_for_param(ty: IntTy, ast_consts: &[i128]) -> Vec<i128> {
    if ty == IntTy::Bool {
        return vec![0, 1];
    }
    let (lo, hi) = ty.bounds(Arch::Bit64);
    let mut seeds = vec![
        0,
        1,
        -1,
        2,
        -2,
        31,
        32,
        33,
        63,
        64,
        lo,
        hi,
        i32::MIN as i128,
        (i32::MIN as i128) + 1,
        (i32::MIN as i128) - 1,
        i32::MAX as i128,
        (i32::MAX as i128) - 1,
        (i32::MAX as i128) + 1,
        u32::MAX as i128,
        (u32::MAX as i128) - 1,
        1 << 16,
        (1 << 16) - 1,
        1 << 30,
        1 << 31,
        (1 << 31) + 1,
        1 << 32,
    ];
    seeds.extend_from_slice(ast_consts);
    seeds.retain(|&v| v >= lo && v <= hi);
    seeds.sort_unstable();
    seeds.dedup();
    seeds
}

fn outcomes_match(a: &ExecOutcome, b: &ExecOutcome) -> bool {
    match (a, b) {
        (ExecOutcome::Panic(p1), ExecOutcome::Panic(p2)) => p1 == p2,
        (ExecOutcome::Return(v1), ExecOutcome::Return(v2)) => {
            v1.len() == v2.len()
                && v1.iter().zip(v2.iter()).all(|(x, y)| match (x, y) {
                    (Val::Bool(b1), Val::Bool(b2)) => b1 == b2,
                    (Val::Int(_, n1), Val::Int(_, n2)) => n1 == n2,
                    _ => false,
                })
        }
        _ => false,
    }
}

fn search_counterexample(
    parsed: &ParsedFn,
    deadline: Instant,
) -> Result<Option<(Vec<(String, i128)>, ExecOutcome, ExecOutcome)>, String> {
    let mut ast_consts = Vec::new();
    collect_constants(&parsed.body, &mut ast_consts);
    let pools: Vec<Vec<i128>> = parsed
        .params
        .iter()
        .map(|p| candidate_values_for_param(p.ty, &ast_consts))
        .collect();

    if pools.is_empty() {
        let o32 = eval_parsed_fn(parsed, &[], Arch::Bit32)?;
        let o64 = eval_parsed_fn(parsed, &[], Arch::Bit64)?;
        if !outcomes_match(&o32, &o64) {
            return Ok(Some((Vec::new(), o32, o64)));
        }
        return Ok(None);
    }

    let mut cur = vec![0i128; pools.len()];
    if let Some(found) = search_cartesian(parsed, &pools, 0, &mut cur, deadline)? {
        return Ok(Some(found));
    }
    Ok(None)
}

fn search_cartesian(
    parsed: &ParsedFn,
    pools: &[Vec<i128>],
    idx: usize,
    cur: &mut Vec<i128>,
    deadline: Instant,
) -> Result<Option<(Vec<(String, i128)>, ExecOutcome, ExecOutcome)>, String> {
    if Instant::now() >= deadline {
        return Err("solver timeout".into());
    }
    if idx == pools.len() {
        let o32 = eval_parsed_fn(parsed, cur, Arch::Bit32)?;
        let o64 = eval_parsed_fn(parsed, cur, Arch::Bit64)?;
        if !outcomes_match(&o32, &o64) {
            let witness = parsed
                .params
                .iter()
                .zip(cur.iter())
                .map(|(p, &v)| (p.name.clone(), v))
                .collect();
            return Ok(Some((witness, o32, o64)));
        }
        return Ok(None);
    }
    let limit = if pools.len() <= 2 { 64 } else { 14 };
    for &v in pools[idx].iter().take(limit) {
        cur[idx] = v;
        if let Some(found) = search_cartesian(parsed, pools, idx + 1, cur, deadline)? {
            return Ok(Some(found));
        }
    }
    Ok(None)
}

#[derive(Debug, Clone, Copy)]
struct Interval {
    ty: IntTy,
    lo: i128,
    hi: i128,
}

impl Interval {
    fn full(ty: IntTy) -> Self {
        let (lo, hi) = ty.bounds(Arch::Bit64);
        Self { ty, lo, hi }
    }

    fn fits_32bit_native(self) -> bool {
        match self.ty {
            IntTy::Int => self.lo >= i32::MIN as i128 && self.hi <= i32::MAX as i128,
            IntTy::Uint => self.lo >= 0 && self.hi <= u32::MAX as i128,
            _ => true,
        }
    }
}

/// Interval covering every value of `ty` that is identical on both
/// architectures: the full range for fixed-width types, the 32-bit range
/// for native-width `int`/`uint` (whose 64-bit range is wider).
fn bounded_interval(ty: IntTy) -> Interval {
    let (lo, hi) = ty.bounds(Arch::Bit32);
    Interval { ty, lo, hi }
}

fn prove_block_parity(
    block: &Block,
    env: &mut BTreeMap<String, Interval>,
    ret_tys: &[IntTy],
) -> Result<bool, String> {
    for stmt in &block.stmts {
        match stmt {
            Stmt::Local(loc) => {
                let name = &loc.names[0];
                let explicit = loc.ty.as_ref().and_then(IntTy::from_type_expr);
                let iv = if loc.values.is_empty() {
                    let ty = explicit.ok_or("untyped var")?;
                    Interval { ty, lo: 0, hi: 0 }
                } else {
                    let rhs = prove_expr_interval(&loc.values[0], env, explicit)?;
                    let ty = explicit.unwrap_or(rhs.ty);
                    let mut out = Interval {
                        ty,
                        lo: rhs.lo,
                        hi: rhs.hi,
                    };
                    if matches!(ty, IntTy::Int | IntTy::Uint) && !out.fits_32bit_native() {
                        return Err(format!(
                            "native-width local `{name}` interval [{}, {}] exceeds 32-bit bounds",
                            out.lo, out.hi
                        ));
                    }
                    let (b_lo, b_hi) = ty.bounds(Arch::Bit32);
                    if out.lo < b_lo || out.hi > b_hi {
                        out = Interval::full(ty);
                    }
                    out
                };
                env.insert(name.clone(), iv);
            }
            Stmt::Assign {
                targets,
                op,
                values,
                ..
            } => {
                let PlaceKind::Ident(name) = &targets[0].kind else {
                    return Err("non-ident assign".into());
                };
                let cur = *env.get(name).ok_or("undefined assign target")?;
                let next_iv = match op {
                    AssignOp::Assign => {
                        let rhs = prove_expr_interval(&values[0], env, Some(cur.ty))?;
                        let iv = Interval {
                            ty: cur.ty,
                            lo: rhs.lo,
                            hi: rhs.hi,
                        };
                        if !iv.fits_32bit_native() {
                            return Err(format!("assignment to `{name}` may overflow 32-bit"));
                        }
                        iv
                    }
                    AssignOp::Inc => Interval {
                        ty: cur.ty,
                        lo: cur.lo.saturating_add(1),
                        hi: cur.hi.saturating_add(1),
                    },
                    AssignOp::Dec => Interval {
                        ty: cur.ty,
                        lo: cur.lo.saturating_sub(1),
                        hi: cur.hi.saturating_sub(1),
                    },
                    _ => Interval::full(cur.ty),
                };
                if !next_iv.fits_32bit_native() {
                    return Err(format!("update to `{name}` may overflow 32-bit"));
                }
                env.insert(name.clone(), next_iv);
            }
            Stmt::If {
                cond,
                then,
                otherwise,
                ..
            } => {
                let _ = prove_expr_interval(cond, env, Some(IntTy::Bool))?;
                let mut then_env = env.clone();
                let mut else_env = env.clone();
                refine_from_cond(cond, true, &mut then_env);
                refine_from_cond(cond, false, &mut else_env);
                let then_ret = prove_block_parity(then, &mut then_env, ret_tys)?;
                let else_ret = if let Some(alt) = otherwise {
                    match alt.as_ref() {
                        Stmt::Block { block: b, .. } => {
                            prove_block_parity(b, &mut else_env, ret_tys)?
                        }
                        Stmt::If { .. } => {
                            let wrapped = Block {
                                stmts: vec![alt.as_ref().clone()],
                                span: alt.span(),
                            };
                            prove_block_parity(&wrapped, &mut else_env, ret_tys)?
                        }
                        _ => return Err("unsupported else branch".into()),
                    }
                } else {
                    false
                };
                if then_ret && else_ret {
                    return Ok(true);
                }
                if !then_ret && else_ret {
                    *env = then_env;
                } else if then_ret && !else_ret {
                    *env = else_env;
                } else {
                    for (k, v) in env.iter_mut() {
                        if let (Some(a), Some(b)) = (then_env.get(k), else_env.get(k)) {
                            v.lo = a.lo.min(b.lo);
                            v.hi = a.hi.max(b.hi);
                        }
                    }
                }
            }
            Stmt::Return { values, .. } => {
                for (expr, &rty) in values.iter().zip(ret_tys.iter()) {
                    let iv = prove_expr_interval(expr, env, Some(rty))?;
                    if matches!(rty, IntTy::Int | IntTy::Uint) && !iv.fits_32bit_native() {
                        return Err("return value interval exceeds 32-bit bounds".into());
                    }
                }
                return Ok(true);
            }
            Stmt::Block { block: b, .. } => {
                if prove_block_parity(b, env, ret_tys)? {
                    return Ok(true);
                }
            }
            _ => return Err("unsupported stmt in parity prover".into()),
        }
    }
    Ok(false)
}

fn refine_from_cond(cond: &Expr, branch: bool, env: &mut BTreeMap<String, Interval>) {
    match cond {
        Expr::Paren { inner, .. } => refine_from_cond(inner, branch, env),
        Expr::Binary {
            op: BinOp::And,
            lhs,
            rhs,
            ..
        } if branch => {
            refine_from_cond(lhs, true, env);
            refine_from_cond(rhs, true, env);
        }
        Expr::Binary { op, lhs, rhs, .. } => {
            let Some((var, bound_op, c)) = extract_var_cmp(lhs, *op, rhs, branch) else {
                return;
            };
            if let Some(iv) = env.get_mut(&var) {
                match bound_op {
                    BinOp::Le => iv.hi = iv.hi.min(c),
                    BinOp::Lt => iv.hi = iv.hi.min(c - 1),
                    BinOp::Ge => iv.lo = iv.lo.max(c),
                    BinOp::Gt => iv.lo = iv.lo.max(c + 1),
                    BinOp::Eq => {
                        iv.lo = iv.lo.max(c);
                        iv.hi = iv.hi.min(c);
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
}

fn extract_var_cmp(lhs: &Expr, op: BinOp, rhs: &Expr, branch: bool) -> Option<(String, BinOp, i128)> {
    let eff_op = if branch {
        op
    } else {
        match op {
            BinOp::Lt => BinOp::Ge,
            BinOp::Le => BinOp::Gt,
            BinOp::Gt => BinOp::Le,
            BinOp::Ge => BinOp::Lt,
            BinOp::Eq => BinOp::Ne,
            BinOp::Ne => BinOp::Eq,
            _ => return None,
        }
    };
    if let (Expr::Ident { name, .. }, Some(c)) = (lhs, eval_const_i128(rhs)) {
        return Some((name.clone(), eff_op, c));
    }
    if let (Some(c), Expr::Ident { name, .. }) = (eval_const_i128(lhs), rhs) {
        let flipped = match eff_op {
            BinOp::Lt => BinOp::Gt,
            BinOp::Le => BinOp::Ge,
            BinOp::Gt => BinOp::Lt,
            BinOp::Ge => BinOp::Le,
            other => other,
        };
        return Some((name.clone(), flipped, c));
    }
    None
}

fn eval_const_i128(expr: &Expr) -> Option<i128> {
    match expr {
        Expr::Paren { inner, .. } => eval_const_i128(inner),
        Expr::Lit {
            kind: LitKind::Int(s),
            ..
        } => parse_int_lit(s),
        Expr::Unary {
            op: UnOp::Neg,
            operand,
            ..
        } => eval_const_i128(operand).map(|v| -v),
        _ => None,
    }
}

fn prove_expr_interval(
    expr: &Expr,
    env: &BTreeMap<String, Interval>,
    hint: Option<IntTy>,
) -> Result<Interval, String> {
    match expr {
        Expr::Paren { inner, .. } => prove_expr_interval(inner, env, hint),
        Expr::Ident { name, .. } => env.get(name).copied().ok_or_else(|| "unknown var".into()),
        Expr::Lit { kind, .. } => match kind {
            LitKind::Bool(_) => Ok(Interval {
                ty: IntTy::Bool,
                lo: 0,
                hi: 1,
            }),
            LitKind::Int(s) => {
                let v = parse_int_lit(s).ok_or("bad lit")?;
                let ty = hint.unwrap_or(IntTy::Int);
                Ok(Interval { ty, lo: v, hi: v })
            }
            _ => Err("unsupported lit".into()),
        },
        Expr::Unary { op, operand, .. } => match op {
            UnOp::Not => {
                let _ = prove_expr_interval(operand, env, Some(IntTy::Bool))?;
                Ok(Interval {
                    ty: IntTy::Bool,
                    lo: 0,
                    hi: 1,
                })
            }
            UnOp::Neg => {
                let iv = prove_expr_interval(operand, env, hint)?;
                let out = Interval {
                    ty: iv.ty,
                    lo: -iv.hi,
                    hi: -iv.lo,
                };
                if !out.fits_32bit_native() {
                    return Err("negation may overflow 32-bit int".into());
                }
                Ok(out)
            }
            UnOp::Addr => Err("addr".into()),
        },
        Expr::Call { callee, args, .. } => {
            let Expr::Ident { name, .. } = callee.as_ref() else {
                return Err("call".into());
            };
            let target = IntTy::from_name(name).ok_or("conv")?;
            let iv = prove_expr_interval(&args[0].value, env, Some(target))?;
            if matches!(target, IntTy::Int | IntTy::Uint) {
                let (b32_lo, b32_hi) = target.bounds(Arch::Bit32);
                if iv.lo < b32_lo || iv.hi > b32_hi {
                    return Err(format!(
                        "conversion `{name}(...)` input interval [{}, {}] exceeds 32-bit range [{b32_lo}, {b32_hi}]",
                        iv.lo, iv.hi
                    ));
                }
            }
            let (b_lo, b_hi) = target.bounds(Arch::Bit32);
            if iv.lo >= b_lo && iv.hi <= b_hi {
                Ok(Interval {
                    ty: target,
                    lo: iv.lo,
                    hi: iv.hi,
                })
            } else {
                Ok(Interval::full(target))
            }
        }
        Expr::Binary { op, lhs, rhs, .. } => match op {
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge | BinOp::And
            | BinOp::Or => {
                let _ = prove_expr_interval(lhs, env, None)?;
                let _ = prove_expr_interval(rhs, env, None)?;
                Ok(Interval {
                    ty: IntTy::Bool,
                    lo: 0,
                    hi: 1,
                })
            }
            BinOp::Add | BinOp::Sub | BinOp::Mul => {
                let a = prove_expr_interval(lhs, env, hint)?;
                let b = prove_expr_interval(rhs, env, hint)?;
                let ty = a.ty;
                let (lo, hi) = match op {
                    BinOp::Add => (a.lo.saturating_add(b.lo), a.hi.saturating_add(b.hi)),
                    BinOp::Sub => (a.lo.saturating_sub(b.hi), a.hi.saturating_sub(b.lo)),
                    BinOp::Mul => {
                        let p = [
                            a.lo.saturating_mul(b.lo),
                            a.lo.saturating_mul(b.hi),
                            a.hi.saturating_mul(b.lo),
                            a.hi.saturating_mul(b.hi),
                        ];
                        (*p.iter().min().unwrap(), *p.iter().max().unwrap())
                    }
                    _ => unreachable!(),
                };
                let out = Interval { ty, lo, hi };
                if matches!(ty, IntTy::Int | IntTy::Uint) && !out.fits_32bit_native() {
                    return Err(format!(
                        "intermediate arithmetic [{lo}, {hi}] may overflow 32-bit"
                    ));
                }
                let (b32_lo, b32_hi) = ty.bounds(Arch::Bit32);
                if lo >= b32_lo && hi <= b32_hi {
                    Ok(out)
                } else {
                    Ok(Interval::full(ty))
                }
            }
            BinOp::Div | BinOp::Mod => {
                let a = prove_expr_interval(lhs, env, hint)?;
                let b = prove_expr_interval(rhs, env, hint)?;
                if matches!(a.ty, IntTy::Int | IntTy::Uint) && !a.fits_32bit_native() {
                    return Err("division operand may overflow 32-bit".into());
                }
                if matches!(b.ty, IntTy::Int | IntTy::Uint) && !b.fits_32bit_native() {
                    return Err("division operand may overflow 32-bit".into());
                }
                // Native-width min / -1 wraps on 32-bit but yields 2^31 on
                // 64-bit; the full-width interval must not hide that.
                if a.ty == IntTy::Int && a.lo <= i32::MIN as i128 && b.lo <= -1 && b.hi >= -1 {
                    return Err("native-width division may hit min / -1 overflow".into());
                }
                Ok(bounded_interval(a.ty))
            }
            BinOp::Shl | BinOp::Shr => {
                let a = prove_expr_interval(lhs, env, hint)?;
                let b = prove_expr_interval(rhs, env, Some(IntTy::Int))?;
                if b.lo < 0 || b.hi >= 32 {
                    return Err("shift amount may be negative or >= 32".into());
                }
                if matches!(a.ty, IntTy::Int | IntTy::Uint) {
                    if !a.fits_32bit_native() {
                        return Err("shift operand may exceed 32-bit".into());
                    }
                    if matches!(op, BinOp::Shl) {
                        // A native-width left shift can wrap on 32-bit while
                        // staying exact on 64-bit; only certify when every
                        // shifted value stays inside 32-bit bounds. Returning
                        // a full-width interval here would let a surrounding
                        // comparison discard the overflow entirely.
                        let lo = if a.lo < 0 {
                            a.lo << (b.hi as u32)
                        } else {
                            a.lo << (b.lo as u32)
                        };
                        let hi = if a.hi > 0 {
                            a.hi << (b.hi as u32)
                        } else {
                            a.hi << (b.lo as u32)
                        };
                        let out = Interval { ty: a.ty, lo, hi };
                        if !out.fits_32bit_native() {
                            return Err("native-width left shift may overflow 32-bit".into());
                        }
                        return Ok(out);
                    }
                    return Ok(bounded_interval(a.ty));
                }
                Ok(Interval::full(a.ty))
            }
            BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor => {
                let a = prove_expr_interval(lhs, env, hint)?;
                let b = prove_expr_interval(rhs, env, hint)?;
                if matches!(a.ty, IntTy::Int | IntTy::Uint)
                    && (!a.fits_32bit_native() || !b.fits_32bit_native())
                {
                    return Err("bitwise operand may exceed 32-bit".into());
                }
                Ok(bounded_interval(a.ty))
            }
        },
        _ => Err("unsupported expr in prover".into()),
    }
}

pub fn check_export_int_parity(f: &FnDecl, timeout: Duration) -> ParityVerdict {
    let parsed = match validate_export(f) {
        Ok(p) => p,
        Err(reason) => return ParityVerdict::Uncertified { reason },
    };

    let deadline = Instant::now() + timeout;
    match search_counterexample(&parsed, deadline) {
        Ok(Some((counterexample, outcome_32, outcome_64))) => {
            return ParityVerdict::Diverges {
                counterexample,
                outcome_32,
                outcome_64,
            };
        }
        Ok(None) => {}
        Err(reason) => return ParityVerdict::Uncertified { reason },
    }

    let mut env: BTreeMap<String, Interval> = parsed
        .params
        .iter()
        .map(|p| (p.name.clone(), Interval::full(p.ty)))
        .collect();
    match prove_block_parity(&parsed.body, &mut env, &parsed.ret_tys) {
        Ok(true) => ParityVerdict::Certified,
        Ok(false) => ParityVerdict::Uncertified {
            reason: "not all paths returned within checked subset".into(),
        },
        Err(reason) => ParityVerdict::Uncertified { reason },
    }
}

pub fn check_file_int_parity(file: &File, timeout: Duration) -> Vec<ExportParityReport> {
    file.fns()
        .filter(|f| f.is_pub)
        .map(|f| ExportParityReport {
            fn_name: f.name.clone(),
            verdict: check_export_int_parity(f, timeout),
        })
        .collect()
}
