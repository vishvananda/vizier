//! Decode the simultaneous-attack condition and its ordinary effect program.
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, NumberExpr,
    TriggerControllerScope, TriggerEventKind, TriggerSubject,
};
use vizier_rules::{
    ActionKind, CapturedRuleKind, DurationKind, Operation, ProposalKind, ValueType,
};

use super::{
    decode::ProgramDecoder,
    fragments::{TokenBuilder, append_power_toughness_modifier, source_subject, target_phrase},
    token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken},
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("source with two other attackers");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::AttackersDeclared
        || trigger.subject != TriggerSubject::SourceWithTwoOtherAttackers
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.step.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || trigger.intervening_condition.is_some()
        || trigger.condition_program.is_some()
        || trigger.observation_condition.is_some()
        || ability.activation.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    if super::artifact_animation_render::mechanic_name(catalog, ability)
        == Some("trigger.battalion")
    {
        output.text("Battalion — ");
    }
    output.text("Whenever ");
    output.extend(source_subject(catalog, face, ability, false));
    output.text(" and at least two other creatures attack, ");
    if ability.programs.continuous.is_empty() {
        output.extend(effect(catalog, face, ability)?);
    } else {
        // The effect retains the ordinary source-pump decoder's full contract.
        let mut pump = ability.clone();
        pump.trigger.as_mut().ok_or_else(invalid)?.subject = TriggerSubject::Source;
        let (power, toughness) =
            super::source_combat_pump_render::pump_modifier(catalog, &pump, None)?;
        output.extend(source_subject(catalog, face, ability, false));
        output.text(" gets ");
        append_power_toughness_modifier(&mut output, power, toughness);
        output.text(" until end of turn.");
    }
    Ok(output.finish())
}

fn effect(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("battalion effect");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let decoder = ProgramDecoder::new(program)?;
    if decoder.proposal(ProposalKind::Damage).is_ok() {
        let mut tokens = super::numeric_render::render_damage(catalog, face, ability)?;
        if let Some(RulesTextToken::Text(text)) = tokens.first_mut() {
            text.get_mut(..1)
                .ok_or_else(invalid)?
                .make_ascii_lowercase();
        }
        return Ok(tokens);
    }
    let mut output = TokenBuilder::default();
    if let Ok([source, _, amount]) = decoder.proposal(ProposalKind::CounterChange) {
        if !ability.targets.is_empty()
            || !matches!(source.value_type, ValueType::Object | ValueType::Target)
            || !program.parameters.contains(source)
            || decoder.integer(*amount)? <= 0
        {
            return Err(invalid());
        }
        let change = decoder.counter_change()?;
        let amount = decoder.integer(*amount)?;
        output.text("put ");
        if amount == 1 {
            output.text(super::fragments::counter_indefinite_article(change.counter));
        } else {
            output.token(RulesTextToken::Number(NumberToken {
                expression: NumberExpr::Constant(amount),
                style: NumberStyle::Digits,
            }));
            output.text(" ");
        }
        output.token(RulesTextToken::Counter(change.counter));
        output.text(if amount == 1 { " on " } else { "s on " });
        output.extend(source_subject(catalog, face, ability, false));
        output.text(".");
    } else {
        let [rule, subject, duration] = decoder.action(ActionKind::CreateRuleEffect)? else {
            return Err(invalid());
        };
        decoder.require_validated_target(*subject)?;
        if decoder.duration(*duration)? != DurationKind::UntilEndOfTurn
            || !program.operations.iter().any(|op| matches!(op, Operation::ConstCapturedRule { out, value: CapturedRuleKind::CantBlock } if out == rule))
        { return Err(invalid()); }
        let [target] = ability.targets.as_slice() else {
            return Err(invalid());
        };
        if target.minimum != 1 || target.maximum != 1 {
            return Err(invalid());
        }
        output.text("target ");
        output.extend(target_phrase(catalog, target)?);
        output.text(" can't block this turn.");
    }
    Ok(output.finish())
}
