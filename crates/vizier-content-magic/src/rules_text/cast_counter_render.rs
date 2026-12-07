//! The optional flag belongs to the counter instruction, not its trigger filter.
pub(super) fn instruction(ability: &crate::AbilityDefinition) -> &'static str {
    if ability
        .traits
        .contains(&crate::AbilityTrait::OptionalResolution)
    {
        ", you may put "
    } else {
        ", put "
    }
}
