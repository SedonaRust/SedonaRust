//
// Copyright (c) 2009 Tridium, Inc.
// Licensed under the Academic Free License version 3.0
//

//! Port of `sedonac.analysis.ControlFlowGraph`.

use super::basic_block::BasicBlock;
use super::depth_first_iterator::DepthFirstIterator;
use super::reverse_postorder_iterator::ReversePostorderIterator;
use crate::ast::{expr, BlockId, ExprId, SlotDefId, Stmt, StmtId, StmtKind};
use crate::compiler_exception::CResult;
use crate::namespace::{throw, Namespace};
use std::cmp::Ordering;
use std::collections::HashMap;

/// Index into [`ControlFlowGraph::arena`]: one `BasicBlock` object.  Arena indices never
/// change and blocks are never dropped from the arena, so an index is a Java reference.
pub type BlockIndex = usize;

/// `ControlFlowGraph.LoopItem`: the break and continue targets of an enclosing loop.
#[derive(Debug, Clone, Copy)]
pub struct LoopItem {
    pub break_target: BlockIndex,
    pub cont_target: BlockIndex,
}

/// The control flow graph of one method body.
///
/// Java keeps the `BasicBlock` objects and the `blocks` membership list apart:
/// `addJump` removes an empty block from `blocks` (`blocks.remove(from)`) and may add a
/// block back later (`if (!blocks.contains(x)) blocks.add(x)`), while the removed block
/// is still referenced from `entryBlock`, `labels`, `LoopItem`s, edges and the builder's
/// locals.  Here every block ever created lives in [`ControlFlowGraph::arena`] (indexed by
/// [`BlockIndex`], never shrinks) and [`ControlFlowGraph::blocks`] is the ordered
/// membership list with Java `ArrayList` semantics (`remove` removes the first
/// occurrence, `contains` compares indices).  `asSet()` is the current members only;
/// `DepthFirstIterator` / `ReversePostorderIterator` start at `entry_block` (which may not
/// be a member) and follow edges to any arena block.
#[derive(Debug, Clone)]
pub struct ControlFlowGraph {
    pub method: SlotDefId,
    /// every `BasicBlock` created for this graph, in creation order
    pub arena: Vec<BasicBlock>,
    /// `blocks`: the blocks currently in the graph, in `ArrayList` order
    pub blocks: Vec<BlockIndex>,
    pub entry_block: BlockIndex,
    /// set by `buildGraph` (equal to `entry_block` for a method without code)
    pub exit_block: BlockIndex,
    /// label name -> block (only looked up)
    pub labels: HashMap<String, BlockIndex>,
    /// `exits`: the blocks that end in a `return`, linked to `exit_block` at the end of
    /// `buildGraph`
    pub exits: Vec<BlockIndex>,
    pub loop_stack: Vec<LoopItem>,
}

impl ControlFlowGraph {
    /// `private ControlFlowGraph(method)`: an empty graph with its entry block.
    fn empty(method: SlotDefId) -> ControlFlowGraph {
        let mut cfg = ControlFlowGraph {
            method,
            arena: Vec::new(),
            blocks: Vec::new(),
            entry_block: 0,
            exit_block: 0,
            labels: HashMap::new(),
            exits: Vec::new(),
            loop_stack: Vec::new(),
        };
        cfg.entry_block = cfg.new_block();
        cfg
    }

    /// `ControlFlowGraph.make(method)`.
    ///
    /// Takes `&mut Namespace` because building the graph allocates statements that are in
    /// no AST block but go into `BasicBlock.stmts` and whose `loc` reaches the output
    /// (`DeadCodeAnalysis` sorts and reports by the first statement's location):
    /// `doWhileStmt` builds a new `Stmt.DoWhile` at the condition's location (sharing the
    /// original's block, cond and label) and `forStmt` wraps the update in a new
    /// `Stmt.ExprStmt`.  Allocate them in `ns.ast.stmts` with `ns.ast.add_stmt` on every
    /// call: `StaticAnalysis` builds a graph per `methodDefs()` entry, inherited same-kit
    /// methods included, and Java makes fresh nodes each time.
    pub fn make(ns: &mut Namespace, method: SlotDefId) -> CResult<ControlFlowGraph> {
        let mut b = Builder { ns, cfg: ControlFlowGraph::empty(method) };
        b.build_graph();
        Ok(b.cfg)
    }

    /// `newBlock()`: a new block, added to `blocks`.
    pub fn new_block(&mut self) -> BlockIndex {
        let b = self.arena.len();
        self.arena.push(BasicBlock::new());
        self.blocks.push(b);
        b
    }

    pub fn block(&self, b: BlockIndex) -> &BasicBlock {
        &self.arena[b]
    }

    pub fn block_mut(&mut self, b: BlockIndex) -> &mut BasicBlock {
        &mut self.arena[b]
    }

    /// `entry()`
    pub fn entry(&self) -> BlockIndex {
        self.entry_block
    }

    /// `exit()`
    pub fn exit(&self) -> BlockIndex {
        self.exit_block
    }

    /// `size()`: the number of basic blocks in the graph.
    pub fn size(&self) -> usize {
        self.blocks.len()
    }

    /// `asArray()`: all the basic blocks in the CFG.
    pub fn as_array(&self) -> Vec<BlockIndex> {
        self.blocks.clone()
    }

    /// `asSet()`: the current members of `blocks` (a `HashSet` of identity-hashed blocks in
    /// Java, so its iteration order is not reproducible; callers sort it, see
    /// `DeadCodeAnalysis`).
    pub fn as_set(&self) -> Vec<BlockIndex> {
        let mut v: Vec<BlockIndex> = Vec::new();
        for &b in &self.blocks {
            if !v.contains(&b) {
                v.push(b);
            }
        }
        v
    }

    /// `depthFirstIterator()`
    pub fn depth_first_iterator(&self) -> DepthFirstIterator {
        DepthFirstIterator::new(self)
    }

    /// `reversePostorderIterator()`
    pub fn reverse_postorder_iterator(&self) -> ReversePostorderIterator {
        ReversePostorderIterator::new(self)
    }

    /// `BasicBlock.addJump(target)`: `from.jumpEdges.add(to); to.backEdges.add(from)`.
    pub fn block_add_jump(&mut self, from: BlockIndex, to: BlockIndex) {
        self.arena[from].jump_edges.push(to);
        self.arena[to].back_edges.push(from);
    }

    /// `BasicBlock.removeJump(target)`: `ArrayList.remove(Object)` on both edge lists (first
    /// occurrence only).
    pub fn block_remove_jump(&mut self, from: BlockIndex, to: BlockIndex) {
        if let Some(i) = self.arena[from].jump_edges.iter().position(|&x| x == to) {
            self.arena[from].jump_edges.remove(i);
        }
        if let Some(i) = self.arena[to].back_edges.iter().position(|&x| x == from) {
            self.arena[to].back_edges.remove(i);
        }
    }

    /// `BasicBlock.hasPathTo(target)`
    pub fn block_has_path_to(&self, from: BlockIndex, target: BlockIndex) -> bool {
        let mut iter = DepthFirstIterator::from_block(from);
        while iter.has_next() {
            if iter.next(self) == target {
                return true;
            }
        }
        false
    }

    /// `addJump(from, to)`: link two blocks, short-cutting an empty `from`.
    fn add_jump(&mut self, from: BlockIndex, to: BlockIndex) {
        if !self.arena[from].has_stmts() {
            // If "from" contains no statements, we can optimize the graph
            // by re-mapping all its jump sources to jump to "to" directly,
            // and then remove "from" from the graph.
            while !self.arena[from].back_edges.is_empty() {
                let to_remap = self.arena[from].back_edges[0];
                self.block_remove_jump(to_remap, from);
                self.block_add_jump(to_remap, to);
            }
            // (`labels.entrySet().contains(from)` compares a BasicBlock with map entries and
            // is never true, so the original's IllegalStateException cannot be thrown)
            if let Some(i) = self.blocks.iter().position(|&x| x == from) {
                self.blocks.remove(i);
            }
        } else {
            self.block_add_jump(from, to);
            if !self.blocks.contains(&from) {
                self.blocks.push(from);
            }
        }

        if !self.blocks.contains(&to) {
            self.blocks.push(to);
        }
    }

    fn add_stmt(&mut self, b: BlockIndex, s: StmtId) {
        self.arena[b].stmts.push(s);
    }

    fn has_stmts(&self, b: BlockIndex) -> bool {
        self.arena[b].has_stmts()
    }
}

/// The graph under construction plus the namespace it reads (`buildGraph` and the
/// statement methods of the original).
struct Builder<'a> {
    ns: &'a mut Namespace,
    cfg: ControlFlowGraph,
}

fn npe(what: &str) -> ! {
    throw("java.lang.NullPointerException", what)
}

impl Builder<'_> {
    fn expr_id(&self, e: ExprId) -> i32 {
        self.ns.ast.expr(e).id
    }

    fn build_graph(&mut self) {
        let m = self.cfg.method;
        let code = self.ns.ast.method(m).code;
        let code = match code {
            None => {
                self.cfg.exit_block = self.cfg.entry_block;
                return;
            }
            Some(c) => c,
        };

        let entry = self.cfg.entry_block;
        self.cfg.exit_block = self.block(entry, Some(code));
        while !self.cfg.exits.is_empty() {
            let b = self.cfg.exits.remove(0);
            let exit = self.cfg.exit_block;
            self.cfg.add_jump(b, exit);
        }
    }

    fn block(&mut self, block: BlockIndex, code_block: Option<BlockId>) -> BlockIndex {
        let code_block = match code_block {
            Some(b) => b,
            None => {
                let qname = self.ns.ast.slot(self.cfg.method).qname.clone();
                throw("java.lang.IllegalStateException", format!("empty codeBlock: {}", qname))
            }
        };
        let mut cur = block;
        let stmts = self.ns.ast.block(code_block).stmts.clone();
        for s in stmts {
            if let Some(label) = self.ns.ast.stmt(s).label.clone() {
                cur = self.label(cur, label);
            }
            cur = self.stmt(cur, s);
        }
        cur
    }

    fn label(&mut self, cur_block: BlockIndex, label_name: String) -> BlockIndex {
        // Note: a labeled statement should always start a new basic block
        match self.cfg.labels.get(&label_name).copied() {
            None => {
                // Haven't seen a goto for this label yet. If the block has statements
                // we need to start a new block.  Otherwise, we just use the given
                // block as the start of the labeled block.
                let mut label_block = cur_block;
                if self.cfg.has_stmts(cur_block) {
                    label_block = self.cfg.new_block();
                    self.cfg.add_jump(cur_block, label_block);
                }
                self.cfg.labels.insert(label_name, label_block);
                label_block
            }
            Some(label_block) => {
                if self.cfg.has_stmts(label_block) {
                    throw("java.lang.IllegalStateException", "label block should be empty");
                }
                self.cfg.add_jump(cur_block, label_block);
                label_block
            }
        }
    }

    ////////////////////////////////////////////////////////////////
    // Statements
    ////////////////////////////////////////////////////////////////

    fn stmt(&mut self, cur_block: BlockIndex, s: StmtId) -> BlockIndex {
        let _level = crate::java_stack::enter(&crate::java_stack::CFG_STMT);
        let kind = self.ns.ast.stmt(s).kind.clone();
        match kind {
            // These statements do not cause a jump
            StmtKind::ExprStmt { .. } | StmtKind::LocalDef(_) | StmtKind::Assert { .. } => {
                self.cfg.add_stmt(cur_block, s);
                cur_block
            }
            StmtKind::If { cond, true_block, false_block } => self.if_stmt(cur_block, s, cond, true_block, false_block),
            StmtKind::For { init, cond, update, block } => self.for_stmt(cur_block, s, init, cond, update, block),
            StmtKind::Foreach { block, .. } => self.foreach_stmt(cur_block, s, block),
            StmtKind::While { cond, block } => self.while_stmt(cur_block, s, cond, block),
            StmtKind::DoWhile { cond, block } => self.do_while_stmt(cur_block, s, cond, block),
            StmtKind::Switch { cases, default_block, .. } => {
                let case_blocks: Vec<Option<BlockId>> = cases.iter().map(|c| c.block).collect();
                self.switch_stmt(cur_block, s, case_blocks, default_block)
            }
            StmtKind::Return { expr, .. } => self.return_stmt(cur_block, s, expr),
            StmtKind::Break => self.break_stmt(cur_block, s),
            StmtKind::Continue => self.continue_stmt(cur_block, s),
            StmtKind::Goto { dest_label, .. } => self.goto_stmt(cur_block, s, dest_label),
        }
    }

    fn return_stmt(&mut self, cur_block: BlockIndex, ret: StmtId, expr: Option<ExprId>) -> BlockIndex {
        // If this is the compiler generated return statement for
        // a void method, we don't want to actually add it as a statement
        let generated = expr.is_none() && {
            let mloc = self.ns.ast.slot(self.cfg.method).loc();
            self.ns.ast.stmt(ret).loc.compare_to(mloc) == Ordering::Equal
        };
        if generated {
            if self.cfg.has_stmts(cur_block) {
                self.cfg.exits.push(cur_block);
                self.cfg.new_block()
            } else {
                cur_block
            }
        } else {
            // This is an explicit "return" statement.
            self.cfg.add_stmt(cur_block, ret);
            self.cfg.exits.push(cur_block);
            self.cfg.new_block()
        }
    }

    fn peek_loop(&self) -> LoopItem {
        match self.cfg.loop_stack.last() {
            Some(l) => *l,
            None => panic!("java.util.EmptyStackException"),
        }
    }

    fn break_stmt(&mut self, cur_block: BlockIndex, s: StmtId) -> BlockIndex {
        self.cfg.add_stmt(cur_block, s);
        let target = self.peek_loop().break_target;
        self.cfg.add_jump(cur_block, target);
        self.cfg.new_block()
    }

    fn continue_stmt(&mut self, cur_block: BlockIndex, s: StmtId) -> BlockIndex {
        self.cfg.add_stmt(cur_block, s);
        let target = self.peek_loop().cont_target;
        self.cfg.add_jump(cur_block, target);
        self.cfg.new_block()
    }

    fn goto_stmt(&mut self, cur_block: BlockIndex, s: StmtId, dest_label: String) -> BlockIndex {
        self.cfg.add_stmt(cur_block, s);

        // If we haven't seen a statement with the destination label
        // yet, go ahead and put one into the label map.
        let target = match self.cfg.labels.get(&dest_label).copied() {
            Some(t) => t,
            None => {
                let t = self.cfg.new_block();
                self.cfg.labels.insert(dest_label, t);
                t
            }
        };
        self.cfg.add_jump(cur_block, target);
        self.cfg.new_block()
    }

    fn if_stmt(&mut self, cur_block: BlockIndex, s: StmtId, cond: ExprId, true_block: BlockId, false_block: Option<BlockId>) -> BlockIndex {
        self.cfg.add_stmt(cur_block, s);

        let after_if = self.cfg.new_block();
        let start_true = self.cfg.new_block();
        let cond_id = self.expr_id(cond);

        // Note: We always process the trueBlock and falseBlock, even in the
        // presence of 'true' and 'false' literals because there might be
        // goto target labels in those blocks.

        // Handle true
        // Only jump to the true block if condition is not the 'false' literal
        if expr::FALSE_LITERAL != cond_id {
            self.cfg.add_jump(cur_block, start_true);
        }
        let end_true = self.block(start_true, Some(true_block));
        self.cfg.add_jump(end_true, after_if);

        // Handle false
        match false_block {
            None => {
                // The only exit path should be through the trueBlock in this case
                //   if (true) {<trueBlock>}
                //   <afterIf>
                if expr::TRUE_LITERAL != cond_id {
                    self.cfg.add_jump(cur_block, after_if);
                }
            }
            Some(fb) => {
                let start_false = self.cfg.new_block();
                // The only exit should be through the trueBlock in this case
                //   if (true) {<trueBlock>}
                //   else {<falseBlock>}
                //   <afterIf>
                if expr::TRUE_LITERAL != cond_id {
                    self.cfg.add_jump(cur_block, start_false);
                }
                let end_false = self.block(start_false, Some(fb));
                self.cfg.add_jump(end_false, after_if);
            }
        }

        after_if
    }

    fn while_stmt(&mut self, cur_block: BlockIndex, s: StmtId, cond: Option<ExprId>, body: BlockId) -> BlockIndex {
        let after_while = self.cfg.new_block();
        let loop_body = self.cfg.new_block();

        let start_while = if self.cfg.has_stmts(cur_block) { self.cfg.new_block() } else { cur_block };
        self.cfg.add_stmt(start_while, s);
        if cur_block != start_while {
            self.cfg.add_jump(cur_block, start_while);
        }

        let cond_id = self.expr_id(cond.unwrap_or_else(|| npe("While.cond")));
        if cond_id != expr::FALSE_LITERAL {
            self.cfg.add_jump(start_while, loop_body);
        }

        self.cfg.loop_stack.push(LoopItem { break_target: after_while, cont_target: start_while });
        let last_body = self.block(loop_body, Some(body));
        self.cfg.loop_stack.pop();
        self.cfg.add_jump(last_body, start_while);

        if cond_id != expr::TRUE_LITERAL {
            self.cfg.add_jump(start_while, after_while);
        }
        after_while
    }

    fn do_while_stmt(&mut self, cur_block: BlockIndex, s: StmtId, cond: Option<ExprId>, body: BlockId) -> BlockIndex {
        let after_do = self.cfg.new_block();

        // Re-write do_while so that location is reported as location of
        // the condition
        let cond = cond.unwrap_or_else(|| npe("DoWhile.cond"));
        let cond_loc = self.ns.ast.expr(cond).loc.clone();
        let label = self.ns.ast.stmt(s).label.clone();
        let mut rewrite = Stmt::new(cond_loc, StmtKind::DoWhile { cond: Some(cond), block: body });
        rewrite.label = label;
        let do_stmt = self.ns.ast.add_stmt(rewrite);

        let start_do = if self.cfg.has_stmts(cur_block) { self.cfg.new_block() } else { cur_block };
        let mut cond_block = start_do;
        if cur_block != start_do {
            self.cfg.add_jump(cur_block, start_do);
        }

        if !self.ns.ast.block(body).is_empty() {
            cond_block = self.cfg.new_block();
            self.cfg.loop_stack.push(LoopItem { break_target: after_do, cont_target: cond_block });
            let last_body = self.block(start_do, Some(body));
            self.cfg.loop_stack.pop();
            self.cfg.add_jump(last_body, cond_block);
        }

        self.cfg.add_stmt(cond_block, do_stmt);
        let cond_id = self.expr_id(cond);
        if expr::TRUE_LITERAL != cond_id {
            self.cfg.add_jump(cond_block, after_do);
        }
        if expr::FALSE_LITERAL != cond_id {
            self.cfg.add_jump(cond_block, start_do);
        }

        after_do
    }

    fn switch_stmt(&mut self, cur_block: BlockIndex, s: StmtId, cases: Vec<Option<BlockId>>, default_block: Option<BlockId>) -> BlockIndex {
        let after_switch = self.cfg.new_block();
        let mut end_prev: Option<BlockIndex> = None;
        self.cfg.add_stmt(cur_block, s);

        // CodeAsm will detect continue in a switch statement and report it,
        // so we just use afterSwitch as the continue location
        self.cfg.loop_stack.push(LoopItem { break_target: after_switch, cont_target: after_switch });
        for case_block in cases {
            let case_block = match case_block {
                None => continue,
                Some(b) => b,
            };

            let start_case = self.cfg.new_block();
            self.cfg.add_jump(cur_block, start_case);
            if let Some(p) = end_prev {
                self.cfg.add_jump(p, start_case);
            }
            end_prev = Some(self.block(start_case, Some(case_block)));
        }
        match default_block {
            None => {
                self.cfg.add_jump(cur_block, after_switch);
                if let Some(p) = end_prev {
                    self.cfg.add_jump(p, after_switch);
                }
            }
            Some(d) => {
                let start_case = self.cfg.new_block();
                self.cfg.add_jump(cur_block, start_case);
                if let Some(p) = end_prev {
                    self.cfg.add_jump(p, start_case);
                }
                let end = self.block(start_case, Some(d));
                self.cfg.add_jump(end, after_switch);
            }
        }
        self.cfg.loop_stack.pop();
        after_switch
    }

    fn for_stmt(
        &mut self,
        cur_block: BlockIndex,
        s: StmtId,
        init: Option<StmtId>,
        cond: Option<ExprId>,
        update: Option<ExprId>,
        body: BlockId,
    ) -> BlockIndex {
        let after_for = self.cfg.new_block();

        if let Some(init) = init {
            self.cfg.add_stmt(cur_block, init);
        }

        let cond_block = if self.cfg.has_stmts(cur_block) { self.cfg.new_block() } else { cur_block };
        if cur_block != cond_block {
            self.cfg.add_jump(cur_block, cond_block);
        }

        self.cfg.add_stmt(cond_block, s);

        let mut update_block = cond_block;
        if let Some(u) = update {
            update_block = self.cfg.new_block();
            let uloc = self.ns.ast.expr(u).loc.clone();
            let us = self.ns.ast.add_stmt(Stmt::new(uloc, StmtKind::ExprStmt { expr: u }));
            self.cfg.add_stmt(update_block, us);
            self.cfg.add_jump(update_block, cond_block);
        }

        let cond_id = cond.map(|c| self.expr_id(c));
        if !self.ns.ast.block(body).is_empty() {
            let start_for = self.cfg.new_block();
            self.cfg.loop_stack.push(LoopItem { break_target: after_for, cont_target: update_block });
            let last_for = self.block(start_for, Some(body));
            self.cfg.add_jump(last_for, update_block);
            self.cfg.loop_stack.pop();

            if cond_id.map_or(true, |id| expr::FALSE_LITERAL != id) {
                self.cfg.add_jump(cond_block, start_for);
            }
        } else {
            self.cfg.add_jump(cond_block, update_block);
        }

        if let Some(id) = cond_id {
            if expr::TRUE_LITERAL != id {
                self.cfg.add_jump(cond_block, after_for);
            }
        }

        after_for
    }

    fn foreach_stmt(&mut self, cur_block: BlockIndex, s: StmtId, body: BlockId) -> BlockIndex {
        let start_for = if self.cfg.has_stmts(cur_block) { self.cfg.new_block() } else { cur_block };
        let start_body = self.cfg.new_block();
        let after_for = self.cfg.new_block();

        self.cfg.add_stmt(start_for, s);
        if cur_block != start_for {
            self.cfg.add_jump(cur_block, start_for);
        }
        self.cfg.add_jump(start_for, start_body);

        self.cfg.loop_stack.push(LoopItem { break_target: after_for, cont_target: start_for });
        let last_body = self.block(start_body, Some(body));
        self.cfg.loop_stack.pop();

        self.cfg.add_jump(last_body, start_for);
        self.cfg.add_jump(start_for, after_for);
        after_for
    }
}
