//! channel_liveness.rs — SPSC linear channel capability & nursery lifecycle invariants (Milestone 1, #4200).
//!
//! Enforces:
//! - Capability split: SPSC linear channel capabilities (`hy.send_cap[T]`, `hy.recv_cap[T]`) via `hy.pipe[T]()`.
//! - Affine transfer semantics: `send_cap` and `recv_cap` move strictly into spawned task closures (affine use-after-move: `HYB-E3001`).
//!   Reference capture (`&tx`, `&rx` or bare capture across task boundary) is rejected with `HYB-E3002`.
//! - Nursery exit terminal invariants: forward CFG dataflow analysis verifies all `send_cap` handles reach `Closed` (`HYB-E4004`),
//!   and all `recv_cap` handles reach `Drained` (`HYB-E4005`).

use hy_diag::{Diagnostic, Span};
use hy_syntax::*;
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelTypestate {
    Fresh,
    Active,
    Closed,
    Drained,
    Moved,
}

#[derive(Debug, Clone)]
pub struct PipeInfo {
    pub tx: String,
    pub rx: String,
    pub tx_state: ChannelTypestate,
    pub rx_state: ChannelTypestate,
    pub def_span: Span,
}

#[derive(Debug, Clone, Default)]
pub struct ScopeState {
    pub pipes: Vec<PipeInfo>,
    /// Capabilities that *may* have been moved on at least one path (used for HYB-E3001).
    pub moved_caps: HashSet<String>,
    /// Capabilities that *must* have been moved on all surviving paths (used for HYB-E4004/E4005).
    pub must_moved_caps: HashSet<String>,
}

pub struct ChannelLivenessChecker {
    file_path: String,
    diags: Vec<Diagnostic>,
    scope_stack: Vec<ScopeState>,
    cap_to_pipe: HashMap<String, usize>,
    pipes_all: Vec<PipeInfo>,
    terminated: bool,
}

impl ChannelLivenessChecker {
    pub fn new(file_path: String) -> Self {
        Self {
            file_path,
            diags: Vec::new(),
            scope_stack: vec![ScopeState::default()],
            cap_to_pipe: HashMap::new(),
            pipes_all: Vec::new(),
            terminated: false,
        }
    }

    pub fn check_file(mut self, file: &File) -> Vec<Diagnostic> {
        for decl in &file.decls {
            if let Decl::Fn(f) = decl {
                self.check_fn(f);
            }
        }
        self.diags
    }

    fn push_scope(&mut self) {
        self.scope_stack.push(ScopeState::default());
    }

    fn pop_scope(&mut self) {
        if let Some(scope) = self.scope_stack.pop() {
            if !self.terminated {
                self.check_terminal_invariants(&scope);
            }
            if let Some(parent) = self.scope_stack.last_mut() {
                parent.moved_caps.extend(scope.moved_caps);
                parent.must_moved_caps.extend(scope.must_moved_caps);
            }
        }
    }

    fn join_branch_states(branches: Vec<(Vec<ScopeState>, bool)>) -> (Vec<ScopeState>, bool) {
        let surviving: Vec<&Vec<ScopeState>> = branches
            .iter()
            .filter(|(_, term)| !*term)
            .map(|(scopes, _)| scopes)
            .collect();
        if surviving.is_empty() {
            return (branches.into_iter().next().unwrap().0, true);
        }
        let mut joined = surviving[0].clone();
        for (s_idx, scope) in joined.iter_mut().enumerate() {
            // May-moved is the union across all surviving branches.
            for br in &surviving[1..] {
                scope.moved_caps.extend(br[s_idx].moved_caps.iter().cloned());
            }
            // Must-moved is the intersection across all surviving branches.
            scope.must_moved_caps.retain(|cap| {
                surviving[1..]
                    .iter()
                    .all(|br| br[s_idx].must_moved_caps.contains(cap))
            });
            // Terminal states (Closed / Drained) hold only if satisfied (closed/drained or
            // must-moved) on ALL surviving branches.
            for (p_idx, pipe) in scope.pipes.iter_mut().enumerate() {
                let tx_name = pipe.tx.clone();
                let all_tx_satisfied = surviving.iter().all(|br| {
                    br[s_idx].pipes[p_idx].tx_state == ChannelTypestate::Closed
                        || br.iter().any(|s| s.must_moved_caps.contains(&tx_name))
                });
                let any_tx_active = surviving
                    .iter()
                    .any(|br| br[s_idx].pipes[p_idx].tx_state == ChannelTypestate::Active);
                pipe.tx_state = if all_tx_satisfied {
                    ChannelTypestate::Closed
                } else if any_tx_active {
                    ChannelTypestate::Active
                } else {
                    ChannelTypestate::Fresh
                };

                let rx_name = pipe.rx.clone();
                let all_rx_satisfied = surviving.iter().all(|br| {
                    br[s_idx].pipes[p_idx].rx_state == ChannelTypestate::Drained
                        || br.iter().any(|s| s.must_moved_caps.contains(&rx_name))
                });
                let any_rx_active = surviving
                    .iter()
                    .any(|br| br[s_idx].pipes[p_idx].rx_state == ChannelTypestate::Active);
                pipe.rx_state = if all_rx_satisfied {
                    ChannelTypestate::Drained
                } else if any_rx_active {
                    ChannelTypestate::Active
                } else {
                    ChannelTypestate::Fresh
                };
            }
        }
        (joined, false)
    }

    fn check_terminal_invariants_at_return(&mut self) {
        let mut all_must_moved: HashSet<String> = HashSet::new();
        for scope in &self.scope_stack {
            all_must_moved.extend(scope.must_moved_caps.iter().cloned());
        }
        let scopes_snapshot: Vec<Vec<PipeInfo>> = self
            .scope_stack
            .iter()
            .map(|s| s.pipes.clone())
            .collect();
        for pipes in scopes_snapshot.iter().rev() {
            for pipe in pipes {
                if !all_must_moved.contains(&pipe.tx) && pipe.tx_state != ChannelTypestate::Closed {
                    self.diags.push(Diagnostic::error(
                        "HYB-E4004",
                        &self.file_path,
                        pipe.def_span,
                        format!(
                            "linear send capability '{}' was not closed before early return",
                            pipe.tx
                        ),
                    ));
                }
                if !all_must_moved.contains(&pipe.rx) && pipe.rx_state != ChannelTypestate::Drained
                {
                    self.diags.push(Diagnostic::error(
                        "HYB-E4005",
                        &self.file_path,
                        pipe.def_span,
                        format!(
                            "linear receive capability '{}' was not drained before early return",
                            pipe.rx
                        ),
                    ));
                }
            }
        }
    }

    fn register_pipe(&mut self, tx_name: String, rx_name: String, def_span: Span) {
        let pipe = PipeInfo {
            tx: tx_name.clone(),
            rx: rx_name.clone(),
            tx_state: ChannelTypestate::Fresh,
            rx_state: ChannelTypestate::Fresh,
            def_span,
        };

        let p_idx = self.pipes_all.len();
        self.pipes_all.push(pipe.clone());
        self.cap_to_pipe.insert(tx_name, p_idx);
        self.cap_to_pipe.insert(rx_name, p_idx);

        if let Some(cur) = self.scope_stack.last_mut() {
            cur.pipes.push(pipe);
        }
    }

    fn check_terminal_invariants(&mut self, scope: &ScopeState) {
        for pipe in &scope.pipes {
            // Check send capability terminal state
            if !scope.must_moved_caps.contains(&pipe.tx) && pipe.tx_state != ChannelTypestate::Closed {
                self.diags.push(Diagnostic::error(
                    "HYB-E4004",
                    &self.file_path,
                    pipe.def_span,
                    format!(
                        "linear send capability '{}' was not closed before scope exit",
                        pipe.tx
                    ),
                ));
            }

            // Check receive capability terminal state
            // If rx was moved into a subtask, the subtask assumed lifecycle responsibility
            if !scope.must_moved_caps.contains(&pipe.rx) && pipe.rx_state != ChannelTypestate::Drained {
                self.diags.push(Diagnostic::error(
                    "HYB-E4005",
                    &self.file_path,
                    pipe.def_span,
                    format!(
                        "linear receive capability '{}' was not drained before scope exit",
                        pipe.rx
                    ),
                ));
            }
        }
    }

    fn check_fn(&mut self, f: &FnDecl) {
        self.terminated = false;
        self.push_scope();
        if let Some(body) = &f.body {
            for stmt in &body.stmts {
                self.check_stmt(stmt);
            }
        }
        self.pop_scope();
        self.terminated = false;
    }

    fn check_stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::Local(decl) => {
                if decl.names.len() == 2 && decl.values.len() == 1 {
                    if self.is_pipe_call(&decl.values[0]) {
                        self.register_pipe(decl.names[0].clone(), decl.names[1].clone(), decl.span);
                        return;
                    }
                }
                for v in &decl.values {
                    self.check_expr(v);
                }
            }
            Stmt::Assign { targets, values, span, .. } => {
                if targets.len() == 2 && values.len() == 1 && self.is_pipe_call(&values[0]) {
                    if let (PlaceKind::Ident(tx_name), PlaceKind::Ident(rx_name)) = (&targets[0].kind, &targets[1].kind) {
                        self.register_pipe(tx_name.clone(), rx_name.clone(), *span);
                        return;
                    }
                }
                for v in values {
                    self.check_expr(v);
                }
            }
            Stmt::Expr { expr, .. } => {
                self.check_expr(expr);
            }
            Stmt::Task { callee, args, span } => {
                self.check_expr(callee);
                for arg in args {
                    self.check_task_arg(&arg.value, *span);
                }
            }
            Stmt::For { kind, body, .. } => {
                match kind {
                    ForKind::Iterate { expr, .. } => {
                        if let Some(cap) = self.get_cap_name(expr) {
                            self.mark_rx_drained(&cap);
                        }
                        self.check_expr(expr);
                    }
                    ForKind::Range { lo, hi, .. } => {
                        self.check_expr(lo);
                        self.check_expr(hi);
                    }
                    ForKind::While { cond } => {
                        self.check_expr(cond);
                    }
                    ForKind::Infinite => {}
                }
                self.push_scope();
                for s in &body.stmts {
                    self.check_stmt(s);
                }
                let has_unconditional_exit = matches!(
                    body.stmts.last(),
                    Some(Stmt::Break { .. } | Stmt::Return { .. })
                );
                if !has_unconditional_exit {
                    for s in &body.stmts {
                        self.check_stmt(s);
                    }
                }
                self.pop_scope();
            }
            Stmt::If {
                init,
                cond,
                then,
                otherwise,
                ..
            } => {
                if let Some(i) = init {
                    self.check_stmt(i);
                }
                self.check_expr(cond);
                let pre_scopes = self.scope_stack.clone();
                let pre_term = self.terminated;

                self.push_scope();
                for s in &then.stmts {
                    self.check_stmt(s);
                }
                self.pop_scope();
                let then_state = (self.scope_stack.clone(), self.terminated);

                let else_state = if let Some(eb) = otherwise {
                    self.scope_stack = pre_scopes;
                    self.terminated = pre_term;
                    self.push_scope();
                    self.check_stmt(eb);
                    self.pop_scope();
                    (self.scope_stack.clone(), self.terminated)
                } else {
                    (pre_scopes, pre_term)
                };

                let (joined, term) = Self::join_branch_states(vec![then_state, else_state]);
                self.scope_stack = joined;
                self.terminated = term;
            }
            Stmt::Block { block, .. } => {
                self.push_scope();
                for s in &block.stmts {
                    self.check_stmt(s);
                }
                self.pop_scope();
            }
            Stmt::Match { subject, arms, .. } => {
                self.check_expr(subject);
                if arms.is_empty() {
                    return;
                }
                let pre_scopes = self.scope_stack.clone();
                let pre_term = self.terminated;
                let has_unguarded_wildcard = arms
                    .iter()
                    .any(|a| matches!(a.pattern, MatchPattern::Wildcard) && a.guard.is_none());
                let mut branch_states = Vec::new();
                for arm in arms {
                    self.scope_stack = pre_scopes.clone();
                    self.terminated = pre_term;
                    if let Some(guard) = &arm.guard {
                        self.check_expr(guard);
                    }
                    self.push_scope();
                    for s in &arm.body.stmts {
                        self.check_stmt(s);
                    }
                    self.pop_scope();
                    branch_states.push((self.scope_stack.clone(), self.terminated));
                }
                if !has_unguarded_wildcard {
                    branch_states.push((pre_scopes, pre_term));
                }
                let (joined, term) = Self::join_branch_states(branch_states);
                self.scope_stack = joined;
                self.terminated = term;
            }
            Stmt::Defer { call, .. } => {
                self.check_expr(call);
            }
            Stmt::Return { values, .. } => {
                for v in values {
                    self.check_expr(v);
                }
                self.check_terminal_invariants_at_return();
                self.terminated = true;
            }
            Stmt::Managed { body, .. } => {
                self.push_scope();
                for s in &body.stmts {
                    self.check_stmt(s);
                }
                self.pop_scope();
            }
            Stmt::Send {
                chan, value, span, ..
            } => {
                if let Some(cap) = self.get_cap_name(chan) {
                    if self.is_moved(&cap) {
                        self.diags.push(Diagnostic::error(
                            "HYB-E3001",
                            &self.file_path,
                            *span,
                            format!("use of moved linear capability '{}'", cap),
                        ));
                    }
                }
                self.check_expr(value);
            }
            Stmt::Select { arms, .. } => {
                if arms.is_empty() {
                    return;
                }
                let pre_scopes = self.scope_stack.clone();
                let pre_term = self.terminated;
                let mut branch_states = Vec::new();
                for arm in arms {
                    self.scope_stack = pre_scopes.clone();
                    self.terminated = pre_term;
                    match &arm.kind {
                        SelectArmKind::Recv { chan, .. } => {
                            if let Some(cap) = self.get_cap_name(chan) {
                                if self.is_moved(&cap) {
                                    self.diags.push(Diagnostic::error(
                                        "HYB-E3001",
                                        &self.file_path,
                                        arm.body.span,
                                        format!("use of moved linear capability '{}'", cap),
                                    ));
                                } else {
                                    self.mark_rx_active(&cap);
                                }
                            }
                        }
                        SelectArmKind::Send { chan, value, .. } => {
                            if let Some(cap) = self.get_cap_name(chan) {
                                if self.is_moved(&cap) {
                                    self.diags.push(Diagnostic::error(
                                        "HYB-E3001",
                                        &self.file_path,
                                        arm.body.span,
                                        format!("use of moved linear capability '{}'", cap),
                                    ));
                                }
                            }
                            self.check_expr(value);
                        }
                        SelectArmKind::Default => {}
                    }
                    self.push_scope();
                    for s in &arm.body.stmts {
                        self.check_stmt(s);
                    }
                    self.pop_scope();
                    branch_states.push((self.scope_stack.clone(), self.terminated));
                }
                let (joined, term) = Self::join_branch_states(branch_states);
                self.scope_stack = joined;
                self.terminated = term;
            }
            _ => {}
        }
    }

    fn check_task_arg(&mut self, arg: &Expr, _call_span: Span) {
        match arg {
            Expr::Move { operand, span } => {
                if let Some(cap) = self.get_cap_name(operand) {
                    if self.is_moved(&cap) {
                        self.diags.push(Diagnostic::error(
                            "HYB-E3001",
                            &self.file_path,
                            *span,
                            format!("affine capability '{}' moved more than once", cap),
                        ));
                    } else {
                        self.mark_moved(&cap);
                    }
                }
            }
            Expr::AddrOf { operand, span } => {
                if let Some(cap) = self.get_cap_name(operand) {
                    self.diags.push(Diagnostic::error(
                        "HYB-E3002",
                        &self.file_path,
                        *span,
                        format!(
                            "reference capture '&{}' of linear capability across task boundary is forbidden",
                            cap
                        ),
                    ));
                }
            }
            Expr::Unary { op, operand, span } if matches!(op, UnOp::Addr) => {
                if let Some(cap) = self.get_cap_name(operand) {
                    self.diags.push(Diagnostic::error(
                        "HYB-E3002",
                        &self.file_path,
                        *span,
                        format!(
                            "reference capture '&{}' of linear capability across task boundary is forbidden",
                            cap
                        ),
                    ));
                }
            }
            Expr::Ident { name, span } => {
                if self.is_cap(name) {
                    self.diags.push(Diagnostic::error(
                        "HYB-E3002",
                        &self.file_path,
                        *span,
                        format!(
                            "unmoved capture '{}' across task boundary is forbidden; must be explicitly transferred with 'move'",
                            name
                        ),
                    ));
                }
            }
            _ => {
                self.check_expr(arg);
            }
        }
    }

    fn check_expr(&mut self, expr: &Expr) {
        match expr {
            Expr::Move { operand, span } => {
                if let Some(cap) = self.get_cap_name(operand) {
                    if self.is_moved(&cap) {
                        self.diags.push(Diagnostic::error(
                            "HYB-E3001",
                            &self.file_path,
                            *span,
                            format!("affine capability '{}' moved more than once", cap),
                        ));
                    } else {
                        self.mark_moved(&cap);
                    }
                }
            }
            Expr::Try { operand, .. } => {
                self.check_expr(operand);
            }
            Expr::FnLit { body, .. } => {
                self.push_scope();
                for s in &body.stmts {
                    self.check_stmt(s);
                }
                self.pop_scope();
            }
            Expr::Call { callee, args, span } => {
                if let Expr::Field { base, name, .. } = callee.as_ref() {
                    if let Some(cap) = self.get_cap_name(base) {
                        if self.is_moved(&cap) {
                            self.diags.push(Diagnostic::error(
                                "HYB-E3001",
                                &self.file_path,
                                *span,
                                format!("use of moved linear capability '{}'", cap),
                            ));
                            return;
                        }

                        match name.as_str() {
                            "close" => {
                                self.mark_tx_closed(&cap);
                            }
                            "drain" => {
                                self.mark_rx_drained(&cap);
                            }
                            "send" => {
                                self.mark_tx_active(&cap);
                            }
                            "recv" => {
                                self.mark_rx_active(&cap);
                            }
                            _ => {}
                        }
                    }
                }
                self.check_expr(callee);
                for a in args {
                    self.check_expr(&a.value);
                }
            }
            Expr::FnLit { body, .. } => {
                self.push_scope();
                for s in &body.stmts {
                    self.check_stmt(s);
                }
                self.pop_scope();
            }
            Expr::Receive { chan, span } => {
                if let Some(cap) = self.get_cap_name(chan) {
                    if self.is_moved(&cap) {
                        self.diags.push(Diagnostic::error(
                            "HYB-E3001",
                            &self.file_path,
                            *span,
                            format!("use of moved linear capability '{}'", cap),
                        ));
                    } else {
                        self.mark_rx_active(&cap);
                    }
                }
            }
            Expr::Ident { name, span } => {
                if self.is_moved(name) {
                    self.diags.push(Diagnostic::error(
                        "HYB-E3001",
                        &self.file_path,
                        *span,
                        format!("use of moved linear capability '{}'", name),
                    ));
                }
            }
            Expr::Binary { lhs, rhs, .. } => {
                self.check_expr(lhs);
                self.check_expr(rhs);
            }
            Expr::Unary { operand, .. } => {
                self.check_expr(operand);
            }
            Expr::Paren { inner, .. } => {
                self.check_expr(inner);
            }
            Expr::Index { base, index, .. } => {
                self.check_expr(base);
                self.check_expr(index);
            }
            _ => {}
        }
    }

    fn is_pipe_call(&self, expr: &Expr) -> bool {
        let mut e = expr;
        while match e {
            Expr::Paren { inner, .. } => {
                e = inner.as_ref();
                true
            }
            Expr::Try { operand, .. } => {
                e = operand.as_ref();
                true
            }
            _ => false,
        } {}
        if let Expr::Call { callee, .. } = e {
            let mut base = callee.as_ref();
            while let Expr::Index { base: inner, .. } | Expr::Paren { inner, .. } = base {
                base = inner.as_ref();
            }
            if let Expr::Field {
                base: pkg, name, ..
            } = base
            {
                if let Expr::Ident { name: pkg_name, .. } = pkg.as_ref() {
                    let head = name.split('[').next().unwrap_or(name.as_str());
                    if pkg_name == "hy" && (head == "pipe" || head == "new_pipe") {
                        return true;
                    }
                }
            }
            if let Expr::Ident { name, .. } = base {
                let head = name.split('[').next().unwrap_or(name.as_str());
                if head == "pipe" || head == "new_pipe" {
                    return true;
                }
            }
        }
        false
    }

    fn get_cap_name(&self, expr: &Expr) -> Option<String> {
        let mut e = expr;
        while let Expr::Paren { inner, .. } = e {
            e = inner.as_ref();
        }
        if let Expr::Ident { name, .. } = e {
            if self.is_cap(name) {
                return Some(name.clone());
            }
        }
        None
    }

    fn is_cap(&self, name: &str) -> bool {
        self.cap_to_pipe.contains_key(name)
    }

    fn is_moved(&self, name: &str) -> bool {
        for scope in self.scope_stack.iter().rev() {
            if scope.moved_caps.contains(name) {
                return true;
            }
        }
        false
    }

    fn mark_moved(&mut self, name: &str) {
        if let Some(scope) = self.scope_stack.last_mut() {
            scope.moved_caps.insert(name.to_string());
            scope.must_moved_caps.insert(name.to_string());
        }
    }

    fn mark_tx_closed(&mut self, name: &str) {
        for scope in self.scope_stack.iter_mut().rev() {
            for p in &mut scope.pipes {
                if p.tx == name {
                    p.tx_state = ChannelTypestate::Closed;
                    return;
                }
            }
        }
    }

    fn mark_tx_active(&mut self, name: &str) {
        for scope in self.scope_stack.iter_mut().rev() {
            for p in &mut scope.pipes {
                if p.tx == name && p.tx_state == ChannelTypestate::Fresh {
                    p.tx_state = ChannelTypestate::Active;
                    return;
                }
            }
        }
    }

    fn mark_rx_drained(&mut self, name: &str) {
        for scope in self.scope_stack.iter_mut().rev() {
            for p in &mut scope.pipes {
                if p.rx == name {
                    p.rx_state = ChannelTypestate::Drained;
                    return;
                }
            }
        }
    }

    fn mark_rx_active(&mut self, name: &str) {
        for scope in self.scope_stack.iter_mut().rev() {
            for p in &mut scope.pipes {
                if p.rx == name && p.rx_state == ChannelTypestate::Fresh {
                    p.rx_state = ChannelTypestate::Active;
                    return;
                }
            }
        }
    }
}
