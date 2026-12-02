//! Port of package `sedonac.analysis`: control flow graphs and the static analyses run by
//! `StaticAnalysis` (dead code, definite assignment, unused code).

pub mod assignment_analysis;
pub mod basic_block;
pub mod cfg_step;
pub mod control_flow_graph;
pub mod dead_code_analysis;
pub mod definite_assignment_analysis;
pub mod depth_first_iterator;
pub mod reverse_postorder_iterator;
pub mod unused_code_analysis;

pub use basic_block::BasicBlock;
pub use control_flow_graph::ControlFlowGraph;
