//! Separate linked entry/leave triggers (CR 607.2a), not an exile duration.

#[cfg(test)]
mod tests;

#[cfg(test)]
pub(crate) fn assert_support() {
    tests::linked_target_exile_compiles_renders_and_roundtrips();
}
