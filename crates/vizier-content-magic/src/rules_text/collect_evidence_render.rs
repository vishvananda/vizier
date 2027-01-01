//! Render the optional instruction from its trigger and payment contract.

use super::fragments::TokenBuilder;
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, ResolutionPaymentCost,
    ResolutionPaymentOutcome, SourceTapCondition, TriggerControllerScope, TriggerEventKind,
    TriggerPlayer, TriggerStep, TriggerSubject,
};
use vizier_rules::{Operation, ProgramKind, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("optional collect evidence action");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let payment = ability.resolution_payment.as_ref().ok_or_else(invalid)?;
    let ResolutionPaymentCost::CollectEvidence {
        exile_event_card: false,
        minimum_mana_value,
        reflexive_ordinal,
    } = payment.cost
    else {
        return Err(invalid());
    };
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || !ability.targets.is_empty()
        || !matches!(
            (trigger.event, trigger.subject),
            (TriggerEventKind::StepOrPhase, TriggerSubject::Any)
                | (TriggerEventKind::AttackersDeclared, TriggerSubject::Source)
        )
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.object_filter.is_some()
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || !trigger.additional_events.is_empty()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.exclude_source
        || payment.payer != TriggerPlayer::AbilityController
        || payment.effect_on != ResolutionPaymentOutcome::Paid
        || payment.preparation_program.is_some()
        || payment.alternate_program.is_some()
        || minimum_mana_value == 0
        || program.kind != ProgramKind::TriggerResolution
        || program.operations.as_slice() != [Operation::Return]
        || program.parameters.len() != 1
        || program.parameters[0].value_type != ValueType::Object
        || !program.captures.is_empty()
    {
        return Err(invalid());
    }
    let lead = match (trigger.step, trigger.controller_scope) {
        (None, TriggerControllerScope::SourceController)
            if trigger.event == TriggerEventKind::AttackersDeclared =>
        {
            "Whenever this creature attacks"
        }
        (Some(TriggerStep::BeginningOfCombat), TriggerControllerScope::SourceController) => {
            "At the beginning of combat on your turn"
        }
        (Some(TriggerStep::Upkeep), TriggerControllerScope::SourceController) => {
            "At the beginning of your upkeep"
        }
        (Some(TriggerStep::Upkeep), TriggerControllerScope::Any) => {
            "At the beginning of each upkeep"
        }
        (Some(TriggerStep::Upkeep), TriggerControllerScope::OpponentOfSourceController) => {
            "At the beginning of each opponent's upkeep"
        }
        (Some(TriggerStep::Draw), TriggerControllerScope::SourceController) => {
            "At the beginning of your draw step"
        }
        (Some(TriggerStep::End), TriggerControllerScope::SourceController) => {
            "At the beginning of your end step"
        }
        (Some(TriggerStep::End), TriggerControllerScope::Any) => {
            "At the beginning of each end step"
        }
        _ => return Err(invalid()),
    };
    let mut output = TokenBuilder::default();
    output.text(format!(
        "{lead}, you may collect evidence {minimum_mana_value}."
    ));
    if let Some(ordinal) = reflexive_ordinal {
        let companion = catalog
            .abilities
            .iter()
            .find(|companion| companion.owner == ability.owner && companion.ordinal == ordinal)
            .ok_or_else(invalid)?;
        let program = companion
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            .ok_or_else(invalid)?;
        let change = super::decode::ProgramDecoder::new(program)?.counter_change()?;
        let [target] = companion.targets.as_slice() else {
            return Err(invalid());
        };
        if change.target_mana_value || change.history_count || change.maximum_total.is_some() {
            return Err(invalid());
        }
        let amount = change.amount.ok_or_else(invalid)?;
        output.text(" When you do, put ");
        if amount == crate::NumberExpr::Constant(1) {
            output.text(super::fragments::counter_indefinite_article(change.counter));
        } else {
            output.token(RulesTextToken::Number(super::token::NumberToken {
                expression: amount.clone(),
                style: super::token::NumberStyle::Word,
            }));
            output.text(" ");
        }
        output.token(RulesTextToken::Counter(change.counter));
        if amount != crate::NumberExpr::Constant(1) {
            output.text("s");
        }
        output.text(" on target ");
        output.extend(super::fragments::target_phrase(catalog, target)?);
        output.text(".");
    }
    let _ = face;
    Ok(output.finish())
}

/// Render the same controller-wide cost contract that casting decodes.
pub(super) fn alternative(program: &vizier_rules::Program) -> Option<Vec<RulesTextToken>> {
    let threshold = crate::decode_collect_evidence_alternative_cost(program)?;
    Some(vec![RulesTextToken::Text(format!(
        "You may collect evidence {threshold} rather than pay the mana cost for spells you cast."
    ))])
}
