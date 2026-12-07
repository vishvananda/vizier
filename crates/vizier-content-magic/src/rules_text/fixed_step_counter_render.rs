//! Render ordinary counter proposals at a controller step boundary.

use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, CounterKind, DefinitionCatalog,
    SourceTapCondition, TriggerEventKind, TriggerSubject,
};
use vizier_rules::{Operation, ProgramKind, ProposalKind, ValueType};

use super::fragments::{TokenBuilder, counter_indefinite_article, number};
use super::misc_render::resolution_program;
use super::token::{NumberStyle, RulesTextErrorKind, RulesTextToken};

pub(super) fn append_prefix(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<(), RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("fixed step counters");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || !crate::ability_contract::unstaged_metadata(ability)
        || !ability.programs.continuous.is_empty()
        || trigger.event != TriggerEventKind::StepOrPhase
        || trigger.subject != TriggerSubject::Any
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.condition_program.is_some()
        || trigger.observation_condition.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.object_filter.is_some()
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
    {
        return Err(invalid());
    }
    super::trigger_render::append_source_controller_step_prefix(
        output, catalog, face, ability, trigger,
    )?;
    output.text(", ");
    Ok(())
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let mut output = TokenBuilder::default();
    append_prefix(&mut output, catalog, face, ability)?;
    if !ability.targets.is_empty() {
        output.extend(super::entry_target_counter_render::render_effect(
            catalog, face, ability,
        )?);
        return Ok(output.finish());
    }
    let invalid = || RulesTextErrorKind::InvalidProgramShape("fixed step player counter");
    let program = resolution_program(catalog, ability)?;
    let [player] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::AsTarget { out: target, input },
        Operation::ConstInt {
            out: kind,
            value: counter,
        },
        Operation::ConstInt {
            out: count,
            value: amount,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if program.kind != ProgramKind::TriggerResolution
        || !program.captures.is_empty()
        || player.value_type != ValueType::Player
        || input != player
        || target.value_type != ValueType::Target
        || kind.value_type != ValueType::Int
        || count.value_type != ValueType::Int
        || inputs.as_slice() != [*target, *kind, *count]
        || *amount <= 0
    {
        return Err(invalid());
    }
    let kind = CounterKind::from_runtime_tag(*counter).ok_or_else(invalid)?;
    output.text("you get ");
    if *amount == 1 {
        output.text(counter_indefinite_article(kind));
    } else {
        output.token(number(*amount, NumberStyle::Word));
        output.text(" ");
    }
    output.token(RulesTextToken::Counter(kind));
    output.text(if *amount == 1 { "." } else { "s." });
    Ok(output.finish())
}
