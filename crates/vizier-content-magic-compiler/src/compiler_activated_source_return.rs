use crate::{AbilityAst, ActivationSpec, AdditionalCostSpec, EffectSpec, ZoneMoveDestination};

pub(crate) fn return_to_owner_hand(
    activation: ActivationSpec,
    additional_costs: Vec<AdditionalCostSpec>,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![move_source_effect(ZoneMoveDestination::OwnerHand)],
            duration: None,
        },
        "activated.move_source_owner_hand",
        "zone.move_source_owner_hand",
    )
}

pub(crate) fn move_source_effect(destination: crate::ZoneMoveDestination) -> EffectSpec {
    EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(crate::SourceMovement {
        object: crate::SourceMovementObject::Source,
        optional: false,
        followup: None,
        destination,
    }))
}

#[cfg(test)]
#[path = "compiler_activated_source_return_tests.rs"]
pub(crate) mod tests;

#[cfg(test)]
pub(super) fn assert_test_contract() {
    tests::assert_discard_cost_is_preserved_when_source_returns_to_owners_hand();
}
