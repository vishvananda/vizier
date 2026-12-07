//! Render fixed damage to every opponent from its checked rule program.

use vizier_rules::{Operation, ProposalKind, QueryKind, SelectorKind, ValueType};

use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog, TargetPredicate,
    TriggerControllerScope, TriggerEventKind, TriggerSubject,
};

use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, append_spell_additional_costs,
};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("each-opponent damage program")
}

fn amount(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<i64, RulesTextErrorKind> {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [controller] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    if controller.value_type != ValueType::Player || !ability.targets.is_empty() {
        return Err(invalid());
    }
    let [
        Operation::ConstInt {
            out: damage_amount,
            value,
        },
        Operation::Select {
            out: players,
            selector: SelectorKind::PlayersInTurnOrder,
            inputs: no_inputs,
            ..
        },
        Operation::Simultaneous {
            operations: batch, ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    let [
        Operation::ForEach {
            collection,
            item: player,
            operations: body,
            ..
        },
    ] = batch.as_slice()
    else {
        return Err(invalid());
    };
    let [
        Operation::Query {
            out: is_opponent,
            kind: QueryKind::PlayersAreOpponents,
            inputs: opponents,
        },
        Operation::If {
            condition,
            then_operations: damage,
            else_operations: no_else,
        },
    ] = body.as_slice()
    else {
        return Err(invalid());
    };
    let [
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs: damage_inputs,
        },
    ] = damage.as_slice()
    else {
        return Err(invalid());
    };
    if !no_inputs.is_empty()
        || collection != players
        || opponents.as_slice() != [*controller, *player]
        || condition != is_opponent
        || !no_else.is_empty()
        || damage_inputs.as_slice() != [*player, *damage_amount]
        || *value <= 0
    {
        return Err(invalid());
    }
    Ok(*value)
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let amount = amount(catalog, ability)?;
    let mut output = TokenBuilder::default();
    append_spell_additional_costs(catalog, &mut output, ability)?;
    if ability.activation.is_some() {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
    }
    super::numeric_render::append_damage_source(&mut output, catalog, face, ability);
    append_damage(&mut output, amount);
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

fn append_damage(output: &mut TokenBuilder, amount: i64) {
    output.text(" deals ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(amount),
        style: NumberStyle::Digits,
    }));
    output.text(" damage to each opponent.");
}

pub(super) fn render_cast(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::SpellCast
        || trigger.subject != TriggerSubject::Any
        || !trigger.additional_events.is_empty()
        || ability.resolution_payment.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.condition_program.is_some()
        || !matches!(
            trigger.observation_condition,
            None | Some(crate::TriggerObservationCondition::SpellCastOutsideHand)
        )
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    super::trigger_render::append_spell_cast_prefix(&mut output, catalog, trigger)?;
    output.text(", ");
    output.extend(super::fragments::source_subject(
        catalog, face, ability, false,
    ));
    append_damage(&mut output, amount(catalog, ability)?);
    Ok(output.finish())
}

pub(super) fn render_entry(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.object_filter != Some(TargetPredicate::PermanentTypes(vec![creature]))
        || trigger.subject != TriggerSubject::Source
        || trigger.controller_scope != TriggerControllerScope::Any
    {
        return Err(invalid());
    }
    let amount = amount(catalog, ability)?;
    let mut output = TokenBuilder::default();
    output.text("When this creature enters, it deals ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(amount),
        style: NumberStyle::Digits,
    }));
    output.text(" damage to each opponent.");
    Ok(output.finish())
}

/// Render a fixed source damage effect at the controller's end step.
pub(super) fn render_controller_end_step(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(crate::TriggerStep::End)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::Any
        || trigger.intervening_condition.is_some()
        || trigger.observation_condition.is_some()
        || !trigger.additional_events.is_empty()
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your end step, ");
    let mut body = render(catalog, face, ability)?;
    if let Some(RulesTextToken::Text(text)) = body.first_mut() {
        text.get_mut(..1)
            .ok_or_else(invalid)?
            .make_ascii_lowercase();
    }
    output.extend(body);
    Ok(output.finish())
}

pub(super) fn render_caster(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let amount = crate::caster_damage_program::amount(catalog, ability).ok_or(
        RulesTextErrorKind::InvalidProgramShape("damage to the observed caster"),
    )?;
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    super::trigger_render::append_spell_cast_prefix(&mut output, catalog, trigger)?;
    output.text(", ");
    output.extend(super::fragments::source_subject(
        catalog, face, ability, false,
    ));
    output.text(" deals ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(amount),
        style: NumberStyle::Digits,
    }));
    output.text(" damage to that player.");
    Ok(output.finish())
}

pub(super) fn render_controlled_entry(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if !crate::ability_contract::unstaged_metadata(ability) {
        return Err(invalid());
    }
    let ability_word = match super::artifact_animation_render::mechanic_name(catalog, ability) {
        Some("damage.landfall_each_opponent") => "Landfall — ",
        _ => "",
    };
    let mut output = TokenBuilder::default();
    super::controlled_entry_counter_render::append_prefix(
        &mut output,
        catalog,
        ability,
        ability_word,
    )?;
    output.text(", ");
    output.extend(super::fragments::source_subject(
        catalog, face, ability, false,
    ));
    append_damage(&mut output, amount(catalog, ability)?);
    Ok(output.finish())
}
