use crate::{
    AbilityDefinition, AbilitySource, AbilityTrait, DefinitionCatalog, TargetPredicate,
    TriggerActivationCostFilter, TriggerActivationKindFilter, TriggerControllerScope,
    TriggerEventKind, TriggerSubject,
};
use vizier_rules::{ProgramKind, ProposalKind, ValueType};

use super::decode::ProgramDecoder;
use super::fragments::{TokenBuilder, object_subject, target_phrase};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};

pub(super) fn render_attached_tap_modal(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached-tap modal trigger",
        ))?;
    let Some(TargetPredicate::PermanentTypes(types)) = &trigger.object_filter else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached-tap modal object filter",
        ));
    };
    if trigger.event != TriggerEventKind::PermanentTapped
        || !trigger.additional_events.is_empty()
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.subject != TriggerSubject::AttachedObject
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.exclude_source
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
        || types.len() != 1
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached-tap modal trigger axes",
        ));
    }
    let Some(choice) = ability.mode_choice.as_ref() else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached-tap modal choice",
        ));
    };
    if choice.minimum != 1 || choice.maximum != 1 || choice.modes.len() != 2 {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached-tap modal mode count",
        ));
    }
    let [damage_mode, life_mode] = choice.modes.as_slice() else {
        unreachable!("checked attached-tap modal mode count")
    };
    let damage_target = one_target(&damage_mode.targets, &TargetPredicate::PlayerOrPlaneswalker)?;
    let life_target = one_target(&life_mode.targets, &TargetPredicate::Player)?;
    let damage_amount = mode_proposal(catalog, damage_mode.program, ProposalKind::Damage)?;
    let life_amount = mode_proposal(catalog, life_mode.program, ProposalKind::LifeChange)?;

    let mut output = TokenBuilder::default();
    let prefix = super::trigger_render::append_simple_trigger_prefix(
        &mut output,
        catalog,
        face,
        ability,
        trigger,
    )?;
    if !matches!(
        prefix,
        super::trigger_render::SimpleTriggerContext::AttachedTapped(_)
    ) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached-tap modal trigger prefix",
        ));
    }
    output.text(", choose one —\n• ");
    output.extend(object_subject(catalog, face, true));
    output.text(" deals ");
    output.token(number(damage_amount));
    output.text(" damage to target ");
    output.extend(target_phrase(catalog, damage_target)?);
    output.text(".\n• Target ");
    output.extend(target_phrase(catalog, life_target)?);
    output.text(" gains ");
    output.token(number(life_amount));
    output.text(" life.");
    Ok(output.finish())
}

fn one_target<'a>(
    targets: &'a [crate::TargetGroupDefinition],
    predicate: &TargetPredicate,
) -> Result<&'a crate::TargetGroupDefinition, RulesTextErrorKind> {
    let [target] = targets else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "one attached-tap modal target",
        ));
    };
    if target.minimum != 1
        || target.maximum != 1
        || !target.distinct
        || &target.predicate != predicate
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached-tap modal target shape",
        ));
    }
    Ok(target)
}

fn mode_proposal(
    catalog: &DefinitionCatalog,
    program_id: crate::ProgramId,
    kind: ProposalKind,
) -> Result<crate::NumberExpr, RulesTextErrorKind> {
    let program = catalog
        .program(program_id)
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached-tap modal mode program",
        ))?;
    if program.kind != ProgramKind::TriggerResolution {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached-tap modal mode program kind",
        ));
    }
    let decoder = ProgramDecoder::new(program)?;
    let [recipient, amount] = decoder.proposal(kind)? else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached-tap modal mode proposal",
        ));
    };
    decoder.require_validated_target(*recipient)?;
    let expected_type = match kind {
        ProposalKind::Damage => ValueType::Target,
        ProposalKind::LifeChange => ValueType::Player,
        _ => unreachable!("attached-tap modal proposals are damage or life change"),
    };
    if recipient.value_type != expected_type {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached-tap modal mode target parameter",
        ));
    }
    decoder.number(*amount)
}

fn number(expression: crate::NumberExpr) -> RulesTextToken {
    RulesTextToken::Number(NumberToken {
        expression,
        style: NumberStyle::Digits,
    })
}
