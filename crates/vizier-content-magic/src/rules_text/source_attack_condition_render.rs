//! Conditional source attacks decoded from their typed guard and effect programs.
use super::{
    fragments::{TokenBuilder, append_power_toughness_modifier, object_subject},
    token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken},
};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, NumberExpr};
use vizier_rules::{IntegerComparison, Operation, ProgramKind, ProposalKind, QueryKind};

pub(super) fn hand_size(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("source attack hand-size guard");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if trigger.intervening_condition.is_some() {
        return Err(invalid());
    }
    let guard = catalog
        .program(trigger.condition_program.ok_or_else(invalid)?)
        .ok_or_else(invalid)?;
    let [source, controller] = guard.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::Query {
            out: count,
            kind: QueryKind::PlayerHandSize,
            inputs,
        },
        Operation::ConstInt {
            out: threshold,
            value: minimum,
        },
        Operation::CompareInt {
            out: holds,
            left,
            right,
            comparison: IntegerComparison::GreaterThanOrEqual,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = guard.operations.as_slice()
    else {
        return Err(invalid());
    };
    if guard.kind != ProgramKind::TriggerCondition
        || source.value_type != vizier_rules::ValueType::Object
        || controller.value_type != vizier_rules::ValueType::Player
        || inputs.as_slice() != [*controller]
        || left != count
        || right != threshold
        || condition != holds
        || !then_operations.is_empty()
        || else_operations.as_slice() != [Operation::Fail { code: 1 }]
        || *minimum < 0
    {
        return Err(invalid());
    }
    let mut ordinary = ability.clone();
    ordinary
        .trigger
        .as_mut()
        .ok_or_else(invalid)?
        .condition_program = None;
    let (power, toughness) =
        super::source_combat_pump_render::pump_modifier(catalog, &ordinary, None)?;
    let mut out = TokenBuilder::default();
    out.text("Whenever ");
    out.extend(object_subject(catalog, face, false));
    out.text(" attacks, if you have ");
    out.token(number(*minimum, NumberStyle::Word));
    out.text(" or more cards in hand, it gets ");
    append_power_toughness_modifier(&mut out, power, toughness);
    out.text(" until end of turn.");
    Ok(out.finish())
}

pub(super) fn double_counters(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid =
        || RulesTextErrorKind::InvalidProgramShape("source attack counter doubling and power draw");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if trigger.event != crate::TriggerEventKind::AttackersDeclared
        || trigger.subject != crate::TriggerSubject::Source
        || trigger.intervening_condition.is_some()
        || trigger.condition_program.is_some()
        || trigger.observation_condition.is_some()
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || !ability.targets.is_empty()
    {
        return Err(invalid());
    }
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let [player, source] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        Operation::Capture {
            capture_tag: 0,
            value: captured,
        },
        Operation::AsTarget {
            out: target,
            input: converted,
        },
        Operation::ConstInt {
            out: kind,
            value: counter,
        },
        Operation::Query {
            out: count,
            kind: QueryKind::ObjectReferenceCounterCount,
            inputs: counter_query,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs: change,
        },
        Operation::Query {
            out: power,
            kind: QueryKind::ObjectPower,
            inputs: power_query,
        },
        Operation::ConstInt {
            out: threshold,
            value: minimum,
        },
        Operation::CompareInt {
            out: holds,
            left,
            right,
            comparison: IntegerComparison::GreaterThanOrEqual,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    let [
        Operation::ConstInt { out: one, value: 1 },
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs: draw,
        },
    ] = then_operations.as_slice()
    else {
        return Err(invalid());
    };
    if *counter != crate::CounterKind::PlusOnePlusOne.runtime_tag()
        || captured != source
        || converted != source
        || counter_query.as_slice() != [*source, *kind]
        || change.as_slice() != [*target, *kind, *count]
        || power_query.as_slice() != [*source]
        || left != power
        || right != threshold
        || condition != holds
        || draw.as_slice() != [*player, *one]
        || !else_operations.is_empty()
    {
        return Err(invalid());
    }
    let mut out = TokenBuilder::default();
    out.text("Whenever ");
    out.extend(object_subject(catalog, face, false));
    out.text(" attacks, double the number of +1/+1 counters on it. Then if it has power ");
    out.token(number(*minimum, NumberStyle::Digits));
    out.text(" or greater, draw a card.");
    Ok(out.finish())
}

fn number(value: i64, style: NumberStyle) -> RulesTextToken {
    RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(value),
        style,
    })
}
