use crate::{AbilityAst, AbilityZone, ActivationSpec, AdditionalCostSpec};

pub(crate) fn graveyard_source_return(
    mut activation: ActivationSpec,
    additional_costs: Vec<AdditionalCostSpec>,
) -> (AbilityAst, &'static str, &'static str) {
    activation.active_zones = Some(vec![AbilityZone::Graveyard]);
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![
                crate::compiler_activated::source_return::move_source_effect(
                    crate::ZoneMoveDestination::OwnerHand,
                ),
            ],
            duration: None,
        },
        "activated.move_card_from_graveyard",
        "zone.move_source_owner_hand",
    )
}
