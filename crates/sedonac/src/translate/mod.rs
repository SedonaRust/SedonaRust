//! Port of package `sedonac.translate`.
//!
//! `Compiler.translate()` throws "translate not supported yet" before any translator runs,
//! so the translators (`AbstractTranslator`, `CTranslator`, `HTranslator`) and the steps
//! `InitTranslate` / `Translate` are unreachable in the original.  Only [`Translation`]
//! (a field of the compiler) is ported; see `DESIGN.md`.

pub mod translation;

pub use translation::Translation;
