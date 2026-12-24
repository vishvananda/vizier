//! Combat damage by a source creature produces mana for its controller.

#[cfg(test)]
#[path = "attached_combat_mana_tests.rs"]
mod tests;

#[cfg(test)]
pub(crate) fn assert_support() {
    tests::mark_of_sakiko_oracle_compiles_and_renders();
}
