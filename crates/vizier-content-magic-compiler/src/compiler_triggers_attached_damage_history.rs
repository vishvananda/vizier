#[cfg(test)]
#[path = "compiler_triggers_attached_damage_history_tests.rs"]
mod tests;

#[cfg(test)]
pub(crate) fn assert_support() {
    tests::vampiric_embrace_compiles_and_renders_through_generic_owners();
}
