//! Render a fixed target counter change caused by this creature entering.

use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog, NumberExpr,
    TargetPredicate, TriggerEventKind, TriggerSubject,
};
use vizier_rules::{Operation, ProgramKind, ProposalKind, ValueType};

use super::decode::ProgramDecoder;
use super::enters_pump_target_render::entry_target_phrase;
use super::fragments::{TokenBuilder, source_subject};
use super::misc_render::resolution_program;
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "entry counter trigger",
        ))?;
    if ability.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::Source
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || !trigger.additional_events.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "entry target counter axes",
        ));
    }
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(source_subject(catalog, face, ability, false));
    output.text(" enters, ");
    output.extend(render_effect(catalog, face, ability)?);
    Ok(output.finish())
}

pub(super) fn render_effect(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("fixed target counter");
    if ability.kind != AbilityKind::Triggered
        || !ability.programs.continuous.is_empty()
        || ability.targets.len() != 1
        || ability.targets[0].minimum != 1
        || ability.targets[0].maximum != 1
        || !matches!(
            ability.targets[0].predicate,
            TargetPredicate::Permanent
                | TargetPredicate::PermanentTypes(_)
                | TargetPredicate::CreatureOrPlaneswalker
                | TargetPredicate::SourceControllerPermanentTypes(_)
                | TargetPredicate::OpponentPermanentTypes(_)
                | TargetPredicate::PermanentSubtypes(_)
                | TargetPredicate::PermanentCharacteristics { .. }
        )
    {
        return Err(invalid());
    }
    let program = resolution_program(catalog, ability)?;
    let decoder = ProgramDecoder::new(program)?;
    let [target] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    if target.value_type != ValueType::Target || program.kind != ProgramKind::TriggerResolution {
        return Err(invalid());
    }
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::ConstInt {
            out: counter_register,
            ..
        },
        Operation::ConstInt {
            out: amount_register,
            ..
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
    if validated != target || inputs.as_slice() != [*target, *counter_register, *amount_register] {
        return Err(invalid());
    }
    let change = decoder.counter_change()?;
    let Some(NumberExpr::Constant(amount)) = change.amount else {
        return Err(invalid());
    };
    if amount <= 0
        || change.maximum_total.is_some()
        || change.history_count
        || change.target_mana_value
    {
        return Err(invalid());
    }

    let mut output = TokenBuilder::default();
    output.text("put ");
    if amount == 1 {
        output.text(super::fragments::counter_indefinite_article(change.counter));
    } else {
        output.token(RulesTextToken::Number(NumberToken {
            expression: NumberExpr::Constant(amount),
            style: NumberStyle::Word,
        }));
        output.text(" ");
    }
    output.token(RulesTextToken::Counter(change.counter));
    if amount != 1 {
        output.text("s");
    }
    output.text(" on ");
    output.extend(entry_target_phrase(catalog, face, ability)?);
    output.text(".");
    Ok(output.finish())
}
