//! The observed player supplying a public choice's typed player parameter.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::{
    AbilityDefinition, AbilityKind, AbilityZone, DefinitionCatalog, SourceTapCondition,
    TargetControllerRelation, TargetOwnerRelation, TargetPredicate, TriggerActivationCostFilter,
    TriggerActivationKindFilter, TriggerCapture, TriggerControllerScope, TriggerEventKind,
    TriggerStep, TriggerSubject, ZoneChangeReasonFilter,
};
use vizier_rules::ProgramKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChoiceActor {
    Controller,
    ActivePlayer,
    SpellCaster,
    DefendingPlayer,
    BattlefieldEntryActor,
}

impl ChoiceActor {
    #[must_use]
    pub const fn capture(self) -> Option<TriggerCapture> {
        match self {
            Self::Controller | Self::ActivePlayer => None,
            Self::SpellCaster => Some(TriggerCapture::SpellCaster),
            Self::DefendingPlayer => Some(TriggerCapture::DefendingPlayer),
            Self::BattlefieldEntryActor => Some(TriggerCapture::BattlefieldEntryActor),
        }
    }
}

/// Admit only an exact trigger binding to the shared selection and consumer.
#[must_use]
pub fn observed_actor(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Option<ChoiceActor> {
    let trigger = ability.trigger.as_ref()?;
    let program = catalog.program(ability.programs.resolution?)?;
    if ability.kind != AbilityKind::Triggered
        || program.kind != ProgramKind::TriggerResolution
        || ability.active_zones.zones != [AbilityZone::Battlefield]
        || !crate::ability_contract::unstaged_metadata(ability)
        || !ability.targets.is_empty()
        || !ability.programs.continuous.is_empty()
        || !trigger.additional_events.is_empty()
        || trigger.intervening_condition.is_some()
        || trigger.observation_condition.is_some()
        || trigger.condition_program.is_some()
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || trigger.exclude_source
        || trigger.from_zone.is_some()
    {
        return None;
    }
    let actor = if trigger.event == TriggerEventKind::StepOrPhase
        && trigger.subject == TriggerSubject::Any
        && trigger.step == Some(TriggerStep::Upkeep)
        && trigger.to_zone.is_none()
        && trigger.captures.is_empty()
        && trigger.object_filter.is_none()
    {
        ChoiceActor::ActivePlayer
    } else if trigger.event == TriggerEventKind::SpellCast
        && trigger.subject == TriggerSubject::Any
        && trigger.step.is_none()
        && trigger.to_zone.is_none()
        && trigger.captures == [TriggerCapture::SpellCaster]
        && trigger.object_filter == Some(TargetPredicate::Spell)
    {
        ChoiceActor::SpellCaster
    } else if trigger.event == TriggerEventKind::AttackersDeclared
        && trigger.subject == TriggerSubject::Source
        && trigger.step.is_none()
        && trigger.to_zone.is_none()
        && trigger.captures == [TriggerCapture::DefendingPlayer]
        && trigger.object_filter.is_none()
    {
        ChoiceActor::DefendingPlayer
    } else if trigger.event == TriggerEventKind::ZoneChange
        && trigger.subject == TriggerSubject::Any
        && trigger.step.is_none()
        && trigger.to_zone == Some(AbilityZone::Battlefield)
        && trigger.captures == [TriggerCapture::BattlefieldEntryActor]
        && trigger
            .object_filter
            .as_ref()
            .is_some_and(|filter| nontoken_creature(catalog, filter))
    {
        ChoiceActor::BattlefieldEntryActor
    } else {
        return None;
    };
    super::decode(program)?;
    Some(actor)
}

fn nontoken_creature(catalog: &DefinitionCatalog, filter: &TargetPredicate) -> bool {
    let Some(creature) = catalog.registries.card_types.id_for("Creature") else {
        return false;
    };
    *filter
        == TargetPredicate::PermanentCharacteristics {
            required_types: vec![creature],
            required_supertypes: Vec::new(),
            required_subtypes: Vec::new(),
            required_keywords: Vec::new(),
            required_colors: Vec::new(),
            excluded_types: Vec::new(),
            excluded_colors: Vec::new(),
            excluded_supertypes: Vec::new(),
            excluded_subtypes: Vec::new(),
            excluded_keywords: Vec::new(),
            controller: TargetControllerRelation::Any,
            owner: TargetOwnerRelation::Any,
            nontoken: true,
            attacking: None,
            exclude_source: false,
            comparisons: Vec::new(),
        }
}
