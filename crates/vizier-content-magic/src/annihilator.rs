//! Decode annihilator from its complete typed attack/sacrifice contract.
use crate::{
    AbilityDefinition, AbilityKind, AbilityPrograms, AbilityZone, DefinitionCatalog,
    ResolutionSacrificeChooser, ResolutionSacrificeOutcome, TargetPredicate, TriggerCapture,
    TriggerControllerScope, TriggerDefinition, TriggerEventKind, TriggerPlayer, TriggerSubject,
};
use vizier_rules::{Operation, ProgramKind};

#[must_use]
pub fn annihilator_amount(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> Option<u16> {
    let sacrifice = ability.resolution_sacrifice.as_ref()?;
    if sacrifice.unless_opponent_counters.is_some()
        || sacrifice.predicate != TargetPredicate::Permanent
        || sacrifice.controller != TriggerPlayer::DefendingPlayer
        || sacrifice.chooser != ResolutionSacrificeChooser::Controller
        || sacrifice.exclude_source
        || sacrifice.source_only
        || sacrifice.effect_on != ResolutionSacrificeOutcome::Always
    {
        return None;
    }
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
        controller_scope: TriggerControllerScope::SourceController,
        exclude_source: false,
        subject: TriggerSubject::Source,
        captures: vec![TriggerCapture::DefendingPlayer],
        observation_condition: None,
    };
    let mut unstaged = ability.clone();
    unstaged.resolution_sacrifice = None;
    if !crate::ability_contract::unstaged_metadata(&unstaged)
        || ability.kind != AbilityKind::Triggered
        || ability.trigger.as_deref() != Some(&expected)
        || ability.active_zones.zones.as_slice() != [AbilityZone::Battlefield]
        || ability.traits
            != std::collections::BTreeSet::from([crate::AbilityTrait::TriggeredAbility])
        || !ability.targets.is_empty()
        || !ability.captures.is_empty()
        || !ability.static_contributions.is_empty()
        || ability.programs
            != (AbilityPrograms {
                resolution: ability.programs.resolution,
                ..AbilityPrograms::default()
            })
    {
        return None;
    }
    let program = catalog.program(ability.programs.resolution?)?;
    (program.kind == ProgramKind::TriggerResolution
        && program.parameters.is_empty()
        && program.captures.is_empty()
        && program.required_capabilities.is_empty()
        && program.operations.as_slice() == [Operation::Return])
    .then_some(sacrifice.minimum)
}
