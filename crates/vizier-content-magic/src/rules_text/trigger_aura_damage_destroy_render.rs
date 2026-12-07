//! Rules text for Aura entry sacrifice and attached-creature damage destruction.

use vizier_rules::{ActionKind, Operation, ProgramKind, ValueType};

use crate::{
    AbilityDefinition, AbilityKind, AbilityZone, DefinitionCatalog, ResolutionSacrificeChooser,
    ResolutionSacrificeOutcome, TargetPredicate, TriggerControllerScope, TriggerEventKind,
    TriggerPlayer, TriggerSubject,
};

use super::super::decode::ProgramDecoder;
use super::super::fragments::TokenBuilder;
use super::super::token::{RulesTextErrorKind, RulesTextToken, TermCase};

pub(super) fn render_combat_sacrifice_destroy(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached combat sacrifice destroy");
    let trigger = trigger(ability)?;
    let sacrifice = ability
        .resolution_sacrifice
        .as_deref()
        .ok_or_else(invalid)?;
    let target_type = target_permanent_type(ability, &invalid)?;
    if !trigger_shape(ability, trigger)
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.event != TriggerEventKind::Damage
        || trigger.object_filter != Some(TargetPredicate::Player)
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject != TriggerSubject::AttachedObjectCombatDamage
        || sacrifice.unless_opponent_counters.is_some()
        || sacrifice.predicate != TargetPredicate::Permanent
        || sacrifice.controller != TriggerPlayer::AbilityController
        || sacrifice.chooser != ResolutionSacrificeChooser::Controller
        || sacrifice.exclude_source
        || !sacrifice.source_only
        || sacrifice.minimum != 0
        || sacrifice.effect_on != ResolutionSacrificeOutcome::Sacrificed
        || ability.resolution_payment.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(invalid());
    }
    let decoder = resolution_decoder(catalog, ability)?;
    if !decoder.destroy_target()? {
        return Err(invalid());
    }

    let mut output = TokenBuilder::default();
    output.text(
        "Whenever enchanted creature deals combat damage to a player, you may sacrifice this Aura. If you do, destroy target ",
    );
    output.token(RulesTextToken::CardType(target_type, TermCase::Lowercase));
    output.text(".");
    Ok(output.finish())
}

pub(super) fn render_entry_sacrifice(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("Aura entry target sacrifice");
    let trigger = trigger(ability)?;
    let sacrifice = ability
        .resolution_sacrifice
        .as_deref()
        .ok_or_else(invalid)?;
    let creature = card_type(catalog, "Creature", &invalid)?;
    if !trigger_shape(ability, trigger)
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::Source
        || ability.targets.len() != 1
        || ability.targets[0].predicate != TargetPredicate::Player
        || sacrifice.predicate
            != TargetPredicate::PermanentTypesOtherThanAttachedObject(vec![creature])
        || sacrifice.controller != (TriggerPlayer::TargetPlayer { target_group: 1 })
        || sacrifice.chooser != ResolutionSacrificeChooser::Controller
        || sacrifice.exclude_source
        || sacrifice.source_only
        || sacrifice.minimum != 1
        || sacrifice.effect_on != ResolutionSacrificeOutcome::Always
        || ability.resolution_payment.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(invalid());
    }
    Ok(vec![RulesTextToken::Text(
        "When this Aura enters, target player sacrifices a creature of their choice other than enchanted creature."
            .to_owned(),
    )])
}

pub(super) fn render_attached_damage_destroy(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached damage destroy");
    let trigger = trigger(ability)?;
    if !trigger_shape(ability, trigger)
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.event != TriggerEventKind::Damage
        || trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject != TriggerSubject::DamageRecipientAttachedObject
        || !ability.targets.is_empty()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(invalid());
    }
    let decoder = resolution_decoder(catalog, ability)?;
    let program = decoder.program;
    let [subject] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::ConstBool {
            out: flag,
            value: true,
        },
        Operation::ApplyAction {
            kind: ActionKind::DestroyObject,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if !matches!(
        program.kind,
        ProgramKind::Resolution | ProgramKind::TriggerResolution
    ) || !program.captures.is_empty()
        || subject.value_type != ValueType::Target
        || flag.value_type != ValueType::Bool
        || inputs.as_slice() != [*subject, *flag]
    {
        return Err(invalid());
    }
    Ok(vec![RulesTextToken::Text(
        "When enchanted creature is dealt damage, destroy it.".to_owned(),
    )])
}

fn trigger(ability: &AbilityDefinition) -> Result<&crate::TriggerDefinition, RulesTextErrorKind> {
    ability
        .trigger
        .as_deref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "Aura damage trigger",
        ))
}

fn trigger_shape(ability: &AbilityDefinition, trigger: &crate::TriggerDefinition) -> bool {
    ability.kind == AbilityKind::Triggered
        && ability.activation.is_none()
        && ability.active_zones.zones.as_slice() == [AbilityZone::Battlefield]
        && trigger.additional_events.is_empty()
        && trigger.step.is_none()
        && trigger.source_tap_condition == crate::SourceTapCondition::Any
        && trigger.activation_cost_filter == crate::TriggerActivationCostFilter::Any
        && trigger.activation_kind_filter == crate::TriggerActivationKindFilter::Any
        && trigger.condition_program.is_none()
        && trigger.intervening_condition.is_none()
        && trigger.zone_change_reason == crate::ZoneChangeReasonFilter::Any
        && !trigger.exclude_source
        && trigger.captures.is_empty()
        && trigger.observation_condition.is_none()
}

fn target_permanent_type(
    ability: &AbilityDefinition,
    invalid: &impl Fn() -> RulesTextErrorKind,
) -> Result<crate::CardTypeId, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    let TargetPredicate::PermanentTypes(types) = &target.predicate else {
        return Err(invalid());
    };
    let [card_type] = types.as_slice() else {
        return Err(invalid());
    };
    if !target.distinct || target.minimum != 1 || target.maximum != 1 {
        return Err(invalid());
    }
    Ok(*card_type)
}

fn card_type(
    catalog: &DefinitionCatalog,
    name: &str,
    invalid: &impl Fn() -> RulesTextErrorKind,
) -> Result<crate::CardTypeId, RulesTextErrorKind> {
    catalog
        .registries
        .card_types
        .id_for(name)
        .ok_or_else(invalid)
}

fn resolution_decoder<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<ProgramDecoder<'a>, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "Aura damage resolution program",
        ))?;
    ProgramDecoder::new(program)
}
