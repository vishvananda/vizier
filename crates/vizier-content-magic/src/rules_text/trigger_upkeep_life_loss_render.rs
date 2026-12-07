//! Render upkeep life loss from its typed resolution, including a trailing condition.
use super::fragments::TokenBuilder;
use super::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, NumberExpr, SourceTapCondition,
    TriggerControllerScope, TriggerEventKind, TriggerStep, TriggerSubject,
};
use vizier_rules::{
    IntegerComparison, MAXIMUM_BOUNDED_ITEMS, Operation, ProposalKind, QueryKind, RegionKind,
    SelectorKind, ValueType,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::Any
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || trigger.observation_condition.is_some()
        || trigger.intervening_condition.is_some()
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || !ability.targets.is_empty()
    {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [player] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    if player.value_type != ValueType::Player {
        return Err(invalid());
    }
    let (payload, subtype) = match program.operations.as_slice() {
        [
            Operation::ConstInt { .. },
            Operation::ProposeEvent { .. },
            Operation::Return,
        ] => (program.operations.as_slice(), None),
        [
            Operation::ResolveRegion {
                out: region,
                kind: RegionKind::Battlefield,
                owner: None,
            },
            Operation::ConstInt {
                out: mask,
                value: type_mask,
            },
            Operation::Select {
                out: all,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: region_inputs,
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: controlled,
                selector: SelectorKind::ObjectsInSetControlledByPlayer,
                inputs: controller_inputs,
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstSubtype {
                out: subtype_register,
                value: subtype,
            },
            Operation::Select {
                out: filtered,
                selector: SelectorKind::ObjectsInSetWithSubtype,
                inputs: subtype_inputs,
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Query {
                out: count,
                kind: QueryKind::ObjectSetSize,
                inputs: size_inputs,
            },
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::CompareInt {
                out: empty,
                left,
                right,
                comparison: IntegerComparison::Equal,
            },
            Operation::If {
                condition,
                then_operations,
                else_operations,
            },
            Operation::Return,
        ] if *type_mask == i64::from(crate::PermanentType::Creature.runtime_bit())
            && region_inputs.as_slice() == [*region, *mask]
            && controller_inputs.as_slice() == [*all, *player]
            && subtype_inputs.as_slice() == [*controlled, *subtype_register]
            && size_inputs.as_slice() == [*filtered]
            && left == count
            && right == zero
            && condition == empty
            && else_operations.is_empty() =>
        {
            (then_operations.as_slice(), Some(subtype.as_str()))
        }
        _ => return Err(invalid()),
    };
    let [
        Operation::ConstInt { out: amount, value },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs,
        },
        Operation::Return,
    ] = payload
    else {
        return Err(invalid());
    };
    if inputs.as_slice() != [*player, *amount] || *value >= 0 {
        return Err(invalid());
    }
    let value = value.checked_neg().ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    output.text("At the beginning of your upkeep, you lose ");
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(value),
        style: NumberStyle::Digits,
    }));
    output.text(" life");
    if let Some(subtype) = subtype {
        output.text(" if you don't control ");
        output.text(if subtype.starts_with(['A', 'E', 'I', 'O', 'U']) {
            "an "
        } else {
            "a "
        });
        output.text(subtype);
    }
    output.text(".");
    Ok(output.finish())
}

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("controller upkeep life loss")
}
