//! Decode the complete attack-copy instruction and its delayed exile contract.
use crate::{
    AbilityDefinition, AbilityKind, AbilityPrograms, AbilityZone, DefinitionCatalog,
    TriggerCapture, TriggerDefinition, TriggerEventKind, TriggerSubject,
};
use vizier_rules::{ActionKind, Operation, ProgramKind, ValueType};

#[must_use]
pub fn is_myriad_keyword(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    let expected = TriggerDefinition {
        event: TriggerEventKind::AttackersDeclared,
        additional_events: Vec::new(),
        step: None,
        source_tap_condition: crate::SourceTapCondition::Any,
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        condition_program: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: crate::TriggerControllerScope::Any,
        exclude_source: false,
        subject: TriggerSubject::Source,
        captures: vec![TriggerCapture::DefendingPlayer],
        observation_condition: None,
    };
    let mut metadata = ability.clone();
    metadata.link = None;
    metadata.token_definitions.clear();
    if !crate::ability_contract::unstaged_metadata(&metadata)
        || ability.kind != AbilityKind::Triggered
        || ability.trigger.as_deref() != Some(&expected)
        || ability.active_zones.zones.as_slice() != [AbilityZone::Battlefield]
        || !ability.targets.is_empty()
        || !ability.static_contributions.is_empty()
        || !ability.captures.is_empty()
        || ability.token_definitions.len() != 1
        || ability.programs
            != (AbilityPrograms {
                resolution: ability.programs.resolution,
                ..AbilityPrograms::default()
            })
    {
        return false;
    }
    let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return false;
    };
    let [source, definition, identity, defender] = program.parameters.as_slice() else {
        return false;
    };
    if program.kind != ProgramKind::TriggerResolution
        || !program.captures.is_empty()
        || [
            source.value_type,
            definition.value_type,
            identity.value_type,
            defender.value_type,
        ] != [
            ValueType::Object,
            ValueType::Definition,
            ValueType::Ability,
            ValueType::Player,
        ]
        || !matches!(program.operations.as_slice(), [Operation::ApplyAction { kind: ActionKind::OfferAttackingCopiesForOtherOpponents, inputs, continuation_slot: Some(0), item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS }, Operation::Return] if inputs == &program.parameters)
    {
        return false;
    }
    let Some(linked) = catalog
        .linked_ability_pair(ability.id)
        .and_then(|id| catalog.ability(id))
    else {
        return false;
    };
    linked.trigger.as_ref().is_some_and(|trigger| {
        trigger.event == TriggerEventKind::StepOrPhase
            && trigger.step == Some(crate::TriggerStep::EndOfCombat)
    }) && linked
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .is_some_and(|program| *program == crate::captured_set_exile_program())
}
