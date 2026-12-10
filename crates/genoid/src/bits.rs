//! Field-width arithmetic shared by composition, planning, and codegen.

/// Largest value a `len`-bit field can hold; saturates at a full word.
#[inline]
pub(crate) fn mask_u64(len: usize) -> u64 {
    if len >= 64 {
        u64::MAX
    } else {
        (1u64 << len) - 1
    }
}

/// Largest value a `len`-bit field can hold as a 128-bit integer.
#[inline]
pub(crate) fn mask_u128(len: usize) -> u128 {
    if len >= 128 {
        u128::MAX
    } else {
        (1u128 << len) - 1
    }
}
