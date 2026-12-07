//! Counts Auras and Equipment attached to the modified creature.

#[cfg(test)]
#[path = "compiler_count_scaled_attached_aura_equipment_tests.rs"]
mod tests;

#[cfg(test)]
pub(crate) fn assert_support() {
    tests::counts_auras_and_equipment_on_the_enchanted_creature();
}
