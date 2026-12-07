//! Render the canonical source-damage trigger from its typed metadata and program.

use super::{
    token::{RulesTextErrorKind, RulesTextToken},
    trigger_render,
};
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, TriggerEventKind, TriggerSubject,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "source damage recipient trigger",
        ))?;
    if trigger.event != TriggerEventKind::Damage
        || trigger.subject != TriggerSubject::DamageRecipientSource
        || trigger.object_filter.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.condition_program.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source damage recipient trigger",
        ));
    }
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let has_life_and_token = [
        vizier_rules::ProposalKind::LifeChange,
        vizier_rules::ProposalKind::CreateToken,
    ]
    .into_iter()
    .all(|expected| {
        program.operations.iter().any(|operation| {
            matches!(operation, vizier_rules::Operation::ProposeEvent { kind, .. } if *kind == expected)
        })
    });
    let mut tokens = if has_life_and_token {
        render_life_and_token(catalog, face, ability)?
    } else {
        trigger_render::render_simple_trigger(catalog, face, ability)
            .or_else(|_| super::proliferate_render::render(catalog, face, ability))
            .or_else(|_| {
                super::trigger_dynamic_render::render_counter_trigger(catalog, face, ability)
            })?
    };
    if catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .is_some_and(|m| m.external_id == "trigger.damage_recipient_ability_word")
    {
        tokens.insert(0, RulesTextToken::Text("Enrage — ".to_owned()));
    }
    Ok(tokens)
}

fn render_life_and_token(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    use super::fragments::{TokenBuilder, object_subject};
    use super::misc_render::{TokenQuantity, append_token_creation};
    use super::token::{NumberStyle, NumberToken};
    use vizier_rules::{Operation, ProgramKind, ProposalKind, ValueType};

    let invalid = || RulesTextErrorKind::InvalidProgramShape("damage life and token");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.controller_scope != crate::TriggerControllerScope::Any
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.observation_condition.is_some()
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.exclude_source
        || !trigger.captures.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
    {
        return Err(invalid());
    }
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let [
        Operation::ConstInt {
            out: amount,
            value: life,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs: life_inputs,
        },
        Operation::ConstInt {
            out: count,
            value: token_count,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::CreateToken,
            inputs: token_inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    let [player, life_value] = life_inputs.as_slice() else {
        return Err(invalid());
    };
    let [definition, recipient, token_value] = token_inputs.as_slice() else {
        return Err(invalid());
    };
    let [token] = ability.token_definitions.as_slice() else {
        return Err(invalid());
    };
    if !matches!(
        program.kind,
        ProgramKind::Resolution | ProgramKind::TriggerResolution
    ) || !ability.targets.is_empty()
        || !program.captures.is_empty()
        || *life <= 0
        || *token_count <= 0
        || life_value != amount
        || token_value != count
        || recipient != player
        || player.value_type != ValueType::Player
        || definition.value_type != ValueType::Definition
        || !(2..=3).contains(&program.parameters.len())
        || !program.parameters.contains(player)
        || !program.parameters.contains(definition)
        || program.parameters.iter().any(|parameter| {
            parameter != player
                && parameter != definition
                && parameter.value_type != ValueType::Ability
        })
    {
        return Err(invalid());
    }
    let mut out = TokenBuilder::default();
    out.text("Whenever ");
    out.extend(object_subject(catalog, face, false));
    out.text(" is dealt damage, you gain ");
    out.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(*life),
        style: NumberStyle::Digits,
    }));
    out.text(" life and ");
    append_token_creation(
        &mut out,
        catalog,
        face,
        TokenQuantity::Fixed(*token_count),
        catalog.token(*token).ok_or_else(invalid)?,
        true,
        false,
    )?;
    out.text(".");
    Ok(out.finish())
}
