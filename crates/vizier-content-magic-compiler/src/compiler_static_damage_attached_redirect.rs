//! Redirect damage between the Aura controller and the enchanted creature.

#[cfg(test)]
#[path = "compiler_static_damage_attached_redirect_tests.rs"]
mod tests;

#[cfg(test)]
pub(crate) fn assert_support() {
    tests::generic_aura_damage_redirect_and_attached_scaling_compile_and_render();
    tests::attached_damage_shapes_round_trip();
}
