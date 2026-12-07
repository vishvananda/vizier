//! Decode a life-total query used as the signed life change (CR 701.9).
use super::super::RulesTextErrorKind;
use super::super::fragments::TokenBuilder;
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, RulesTextToken, TriggerSubject};
use vizier_rules::{Operation, ProgramKind, ProposalKind, QueryKind, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    let Some(trigger) = &ability.trigger else {
        return Ok(None);
    };
    if trigger.subject != TriggerSubject::EnchantedCreatureCombatDamage {
        return Ok(None);
    }
    let invalid = || RulesTextErrorKind::InvalidProgramShape("enchanted combat damage double life");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [subject] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::Query {
            out: controller,
            kind: QueryKind::Controller,
            inputs: controller_inputs,
        },
        Operation::Query {
            out: amount,
            kind: QueryKind::PlayerLifeTotal,
            inputs: life_inputs,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs: change_inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if program.kind != ProgramKind::TriggerResolution
        || subject.value_type != ValueType::Object
        || controller_inputs != &[*subject]
        || life_inputs != &[*controller]
        || change_inputs != &[*controller, *amount]
        || !program.captures.is_empty()
        || trigger.event != crate::TriggerEventKind::Damage
        || trigger.object_filter != Some(crate::TargetPredicate::Player)
        || trigger.controller_scope != crate::TriggerControllerScope::Any
        || !ability.targets.is_empty()
        || !trigger.captures.is_empty()
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.observation_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.exclude_source
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.active_zones.zones != [crate::AbilityZone::Battlefield]
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.extend(super::super::fragments::attached_subject(
        catalog, face, false,
    )?);
    output.text(" deals combat damage to a player, double its controller's life total.");
    Ok(Some(output.finish()))
}
