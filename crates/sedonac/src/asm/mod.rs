//! Port of package `sedonac.asm`: assembles the AST into IR (`KitAsm` -> `TypeAsm` ->
//! `CodeAsm`).

pub mod code_asm;
pub mod kit_asm;
pub mod type_asm;

pub use code_asm::CodeAsm;
pub use kit_asm::KitAsm;
pub use type_asm::TypeAsm;
