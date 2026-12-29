//! Every item here must be rejected by a derive macro.
//!
//! This crate is excluded from the workspace because it must not compile.
//! `check-complex` builds it and compares the error with `../outputs/`.
use struct_patch::Substrate;

/// A type parameter
#[derive(Substrate)]
pub struct GenericSubstrate<T> {
    pub value: T,
}

/// A lifetime
#[derive(Substrate)]
pub struct BorrowSubstrate<'a> {
    pub value: &'a u8,
}

/// A `where` clause on its own, with no parameter
#[derive(Substrate)]
pub struct WhereSubstrate
where
    u8: Default,
{
    pub value: u8,
}
