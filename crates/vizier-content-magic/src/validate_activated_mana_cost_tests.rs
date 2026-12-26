use std::collections::BTreeSet;

use super::*;
use crate::{
    AbilityDefId, AbilityOwner, AbilityPrograms, ActivationAuthority, ActivationDefinition,
    ActivationSourceDisposition, ActivationTiming, ActivationTracking, CostExprId, FaceDefId,
    MechanicId, ProgramId, ZonePredicate,
};

fn any_color_mana_ability(mana_cost: Option<CostExprId>) -> AbilityDefinition {
    let activation = ActivationDefinition {
        loyalty_cost: None,
        mana_cost,
        dynamic_mana_cost: None,
        variable_mana_cost_counter: None,
        variable_mana_cost_value: None,
        taps_source: false,
        untaps_source: false,
        source_disposition: ActivationSourceDisposition::None,
        source_counter_cost: None,
        is_mana_ability: true,
        notes_mana_kind_slot: None,
        mana_kind_choices: vec![
            ManaKind::White,
            ManaKind::Blue,
            ManaKind::Black,
            ManaKind::Red,
            ManaKind::Green,
        ],
        mana_spend_restrictions: Vec::new(),
        timing: ActivationTiming::Any,
        conditions: Vec::new(),
        tracking: ActivationTracking::None,
        authority: ActivationAuthority::Controller,
        cost_adjustment: None,
        mana_colors_among: None,
    };

    AbilityDefinition {
        id: AbilityDefId::from_index(0),
        owner: AbilityOwner::Face(FaceDefId::from_index(0)),
        ordinal: 1,
        kind: AbilityKind::Activated,
        active_zones: ZonePredicate {
            zones: vec![AbilityZone::Battlefield],
        },
        activation: Some(Box::new(activation)),
        additional_costs: Vec::new(),
        target_count_cost_increase: None,
        variable_mana_requirement: None,
        variable_mana_life_gain_bound: None,
        variable_maximum: None,
        trigger: None,
        trigger_rule: None,
        resolution_payment: None,
        resolution_sacrifice: None,
        resolution_object_choice: None,
        resolution_number_choice: None,
        resolution_subgame: None,
        resolution_objects: Vec::new(),
        resolution_mana_spend_restrictions: Vec::new(),
        static_contributions: Vec::new(),
        targets: Vec::new(),
        mode_choice: None,
        traits: BTreeSet::from([AbilityTrait::ManaAbility]),
        captures: Vec::new(),
        link: None,
        emblem_definition: None,
        named_conjure_definitions: Vec::new(),
        token_definitions: Vec::new(),
        mechanic: MechanicId::from_index(0),
        programs: AbilityPrograms {
            resolution: Some(ProgramId::from_index(0)),
            ..AbilityPrograms::default()
        },
        display: None,
    }
}

pub(crate) fn non_tapping_any_color_mana_activation_cost_shape_is_valid() {
    assert!(valid_activated_ability_shape(&any_color_mana_ability(
        Some(CostExprId::from_index(0))
    )));
    assert!(!valid_activated_ability_shape(&any_color_mana_ability(
        None
    )));
}
