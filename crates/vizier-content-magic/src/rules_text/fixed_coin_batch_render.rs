use vizier_rules::{
    ActionKind, DurationKind, IntegerComparison, Operation, Program, ProgramKind, Register,
    ValueType,
};

use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, GrantedKeyword, NumberExpr,
    TriggerEventKind, TriggerSubject,
};

use super::fragments::{TokenBuilder, source_subject};
use super::misc_render::resolution_program;
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken, TermCase};

const INVALID: RulesTextErrorKind = RulesTextErrorKind::InvalidProgramShape("fixed coin batch");

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability.trigger.as_ref().ok_or(INVALID)?;
    if trigger.event != TriggerEventKind::AttackersDeclared
        || trigger.subject != TriggerSubject::Source
        || !ability.targets.is_empty()
    {
        return Err(INVALID);
    }
    let primary = resolution_program(catalog, ability)?;
    let count = primary_count(primary).ok_or(INVALID)?;
    let linked = catalog
        .linked_ability_pair(ability.id)
        .and_then(|id| catalog.ability(id))
        .ok_or(INVALID)?;
    let branch = resolution_program(catalog, linked)?;
    let mut output = TokenBuilder::default();
    output.text("Whenever ");
    output.extend(source_subject(catalog, face, ability, false));
    output.text(" attacks, flip ");
    if count == 1 {
        output.text("a coin.");
    } else {
        output.token(RulesTextToken::Number(NumberToken {
            expression: NumberExpr::Constant(count),
            style: NumberStyle::Word,
        }));
        output.text(" coins.");
    }
    let keywords = face_keywords(branch, count).ok_or(INVALID)?;
    for (face_result, keyword) in [("heads", keywords[0]), ("tails", keywords[1])] {
        output.text(match count {
            1 => " If the coin comes up ",
            2 => " If both coins come up ",
            _ => " If all the coins come up ",
        });
        output.text(face_result);
        output.text(", ");
        output.extend(source_subject(catalog, face, ability, false));
        output.text(" gains ");
        output.token(RulesTextToken::Keyword(
            super::modal_render::keyword_id(catalog, keyword)?,
            TermCase::Lowercase,
        ));
        output.text(" until end of turn.");
    }
    Ok(output.finish())
}

fn primary_count(program: &Program) -> Option<i64> {
    let [ability] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ConstInt {
            out: amount,
            value: count,
        },
        Operation::ApplyAction {
            kind: ActionKind::SampleFixedCoinBatch,
            inputs,
            continuation_slot: None,
            item_bound,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (program.kind == ProgramKind::TriggerResolution
        && ability.value_type == ValueType::Ability
        && (1..=i64::from(*item_bound)).contains(count)
        && inputs.as_slice() == [*ability, *amount])
    .then_some(*count)
}

fn face_keywords(program: &Program, count: i64) -> Option<[GrantedKeyword; 2]> {
    let [result, source, ability] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::AsTarget { out: target, input },
        heads @ ..,
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    if program.kind != ProgramKind::TriggerResolution
        || [result.value_type, source.value_type, ability.value_type]
            != [ValueType::Int, ValueType::Object, ValueType::Ability]
        || input != source
    {
        return None;
    }
    let (heads, tails) = heads.split_at_checked(3)?;
    Some([
        face_keyword(heads, *result, *target, *ability, count)?,
        face_keyword(tails, *result, *target, *ability, 0)?,
    ])
}

fn face_keyword(
    operations: &[Operation],
    result: Register,
    target: Register,
    ability: Register,
    required: i64,
) -> Option<GrantedKeyword> {
    let [
        Operation::ConstInt { out: limit, value },
        Operation::CompareInt {
            out: matching,
            left,
            right,
            comparison: IntegerComparison::Equal,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
    ] = operations
    else {
        return None;
    };
    let [
        Operation::ConstInt {
            out: keyword,
            value: tag,
        },
        Operation::Capture {
            capture_tag: 0,
            value: effect_target,
        },
        Operation::Capture {
            capture_tag: 1,
            value: effect_keyword,
        },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = then_operations.as_slice()
    else {
        return None;
    };
    if *value != required
        || *left != result
        || right != limit
        || condition != matching
        || !else_operations.is_empty()
        || *effect_target != target
        || effect_keyword != keyword
        || inputs.as_slice() != [ability, *duration]
    {
        return None;
    }
    GrantedKeyword::from_runtime_tag(*tag)
}
