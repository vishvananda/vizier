//! Prefixes shared by simple triggered-ability rules-text renderers.

use crate::{
    AbilityDefinition, AbilitySource, AbilityTrait, AbilityZone, DefinitionCatalog,
    TriggerControllerScope, TriggerDefinition, TriggerEventKind, TriggerStep, TriggerSubject,
};

use super::super::fragments::{TokenBuilder, effect_recipient, object_subject};
use super::super::token::RulesTextErrorKind;

pub(in super::super) fn append_source_entry_or_attack_prefix(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    trigger: &TriggerDefinition,
) -> Result<bool, RulesTextErrorKind> {
    if trigger.additional_events != [TriggerEventKind::AttackersDeclared] {
        return Ok(false);
    }
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::Source
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.observation_condition.is_some()
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || ability.activation.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source enters or attacks",
        ));
    }
    output.text("Whenever ");
    output.extend(super::super::fragments::source_subject(
        catalog, face, ability, false,
    ));
    output.text(" enters or attacks");
    Ok(true)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in super::super) enum SimpleTriggerContext {
    AttachedDies,
    AttachedUpkeep,
    ControllerUpkeep,
    ControllerEnd,
    ControllerBeginningCombat,
    EachUpkeep,
    SourceDealtDamage,
    SourceDies,
    SourceEnters,
    ControlledEntry,
    SourceLeaves,
    ZoneChange(crate::CardTypeId),
    ManaActivation,
    SourceTapped,
    AttachedTapped(crate::CardTypeId),
    OpponentSubtypeTapped,
    ControllerDraw,
    AttachedControllerDraw,
    EachDraw,
    LaterLandPlay,
    StateCondition,
    SourceAttacks,
    SourceAttacksUnblocked,
}

impl SimpleTriggerContext {
    pub(in super::super) fn is_modal_context(self) -> bool {
        matches!(
            self,
            Self::SourceEnters
                | Self::ControllerBeginningCombat
                | Self::ControllerUpkeep
                | Self::ControllerEnd
                | Self::EachUpkeep
                | Self::ControllerDraw
                | Self::AttachedControllerDraw
                | Self::EachDraw
        )
    }
}

pub(in super::super) fn append_simple_trigger_prefix(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    trigger: &TriggerDefinition,
) -> Result<SimpleTriggerContext, RulesTextErrorKind> {
    match trigger.event {
        TriggerEventKind::StepOrPhase => {
            append_simple_step_prefix(output, catalog, face, ability, trigger)
        }
        TriggerEventKind::ZoneChange => {
            super::append_simple_zone_prefix(output, catalog, face, ability, trigger)
        }
        TriggerEventKind::Damage
            if trigger.subject == TriggerSubject::DamageRecipientSource
                && trigger.controller_scope == TriggerControllerScope::Any
                && trigger.object_filter.is_none() =>
        {
            output.text("Whenever ");
            output.extend(object_subject(catalog, face, false));
            output.text(" is dealt damage");
            Ok(SimpleTriggerContext::SourceDealtDamage)
        }
        TriggerEventKind::AbilityActivated => {
            output.text("Whenever a player taps a land for mana");
            Ok(SimpleTriggerContext::ManaActivation)
        }
        TriggerEventKind::PermanentTapped => {
            super::append_simple_tapped_prefix(output, catalog, face, ability, trigger)
        }
        TriggerEventKind::LandPlayed
            if trigger.controller_scope == TriggerControllerScope::SourceController
                && trigger.observation_condition.is_none() =>
        {
            output
                .text("Whenever you play a land, if it wasn't the first land you played this turn");
            Ok(SimpleTriggerContext::LaterLandPlay)
        }
        TriggerEventKind::StateTrigger => {
            super::super::permanent_condition_render::append_state_trigger_prefix(
                output, catalog, face, trigger,
            )?;
            Ok(SimpleTriggerContext::StateCondition)
        }
        TriggerEventKind::AttackersDeclared
            if trigger.subject == TriggerSubject::Source
                && matches!(
                    trigger.controller_scope,
                    TriggerControllerScope::Any | TriggerControllerScope::SourceController
                )
                && trigger.object_filter.is_none() =>
        {
            output.text("Whenever ");
            output.extend(super::super::fragments::source_subject(
                catalog, face, ability, false,
            ));
            output.text(" attacks");
            Ok(SimpleTriggerContext::SourceAttacks)
        }
        TriggerEventKind::AttackerUnblocked
            if trigger.subject == TriggerSubject::Source
                && trigger.controller_scope == TriggerControllerScope::Any
                && trigger.object_filter.is_none() =>
        {
            output.text("Whenever ");
            output.extend(object_subject(catalog, face, false));
            output.text(" attacks and isn't blocked");
            Ok(SimpleTriggerContext::SourceAttacksUnblocked)
        }
        _ => Err(RulesTextErrorKind::InvalidProgramShape(
            "supported simple trigger event",
        )),
    }
}

pub(in super::super) fn append_source_controller_step_prefix(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    trigger: &TriggerDefinition,
) -> Result<(), RulesTextErrorKind> {
    if !matches!(
        append_simple_trigger_prefix(output, catalog, face, ability, trigger)?,
        SimpleTriggerContext::ControllerUpkeep
            | SimpleTriggerContext::ControllerEnd
            | SimpleTriggerContext::ControllerDraw
            | SimpleTriggerContext::ControllerBeginningCombat
            | SimpleTriggerContext::SourceAttacks
    ) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-controller step trigger",
        ));
    }
    Ok(())
}

pub(super) fn append_simple_step_prefix(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    trigger: &TriggerDefinition,
) -> Result<SimpleTriggerContext, RulesTextErrorKind> {
    match (trigger.step, trigger.controller_scope) {
        (
            Some(TriggerStep::Upkeep),
            TriggerControllerScope::Any | TriggerControllerScope::AttachedController,
        ) if ability.traits.contains(&AbilityTrait::UsesAttachedObject) => {
            output.text("At the beginning of the upkeep of ");
            output.extend(effect_recipient(catalog, face, ability, false)?);
            output.text("'s controller");
            Ok(SimpleTriggerContext::AttachedUpkeep)
        }
        (Some(TriggerStep::Upkeep), TriggerControllerScope::Any) => {
            output.text("At the beginning of each player's upkeep");
            Ok(SimpleTriggerContext::EachUpkeep)
        }
        (Some(TriggerStep::Upkeep), TriggerControllerScope::SourceController) => {
            output.text("At the beginning of your upkeep");
            Ok(SimpleTriggerContext::ControllerUpkeep)
        }
        (Some(TriggerStep::BeginningOfCombat), TriggerControllerScope::SourceController) => {
            output.text("At the beginning of combat on your turn");
            Ok(SimpleTriggerContext::ControllerBeginningCombat)
        }
        (Some(TriggerStep::Draw), TriggerControllerScope::SourceController) => {
            output.text("At the beginning of your draw step");
            super::append_source_tap_condition(output, catalog, face, trigger.source_tap_condition);
            Ok(SimpleTriggerContext::ControllerDraw)
        }
        (Some(TriggerStep::Draw), TriggerControllerScope::AttachedController)
            if ability.traits.contains(&AbilityTrait::UsesAttachedObject) =>
        {
            output.text("At the beginning of the draw step of ");
            output.extend(effect_recipient(catalog, face, ability, false)?);
            output.text("'s controller");
            Ok(SimpleTriggerContext::AttachedControllerDraw)
        }
        (Some(TriggerStep::Draw), TriggerControllerScope::Any) => {
            output.text("At the beginning of each player's draw step");
            super::append_source_tap_condition(output, catalog, face, trigger.source_tap_condition);
            Ok(SimpleTriggerContext::EachDraw)
        }
        (Some(TriggerStep::End), TriggerControllerScope::Any) => {
            output.text("At the beginning of the end step");
            Ok(SimpleTriggerContext::StateCondition)
        }
        (Some(TriggerStep::End), TriggerControllerScope::SourceController) => {
            output.text("At the beginning of your end step");
            Ok(SimpleTriggerContext::ControllerEnd)
        }
        _ => Err(RulesTextErrorKind::InvalidProgramShape(
            "supported simple step trigger",
        )),
    }
}
