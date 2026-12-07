//! Decode Station's typed activation rather than retaining source text.
use std::fmt::Write as _;

use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, ActivationTiming, AdditionalCostDefinition, DefinitionCatalog,
    TargetPredicate,
};
use vizier_rules::{Operation, ProposalKind, QueryKind, Register, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: crate::AbilitySource<'_>,
    ability: &AbilityDefinition,
    include_reminder: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let bad = || {
        RulesTextErrorKind::InvalidProgramShape("station tap cost and power-based charge counters")
    };
    let activation = ability.activation.as_ref().ok_or_else(bad)?;
    let [
        AdditionalCostDefinition::TapPermanent(TargetPredicate::PermanentCharacteristics {
            required_types,
            controller: crate::TargetControllerRelation::SourceController,
            exclude_source: true,
            ..
        }),
    ] = ability.additional_costs.as_slice()
    else {
        return Err(bad());
    };
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(bad)?;
    let cost = activation
        .mana_cost
        .and_then(|id| catalog.cost(id))
        .ok_or_else(bad)?;
    if required_types != &[creature]
        || activation.timing != ActivationTiming::Sorcery
        || activation.taps_source
        || !cost.symbols.is_empty()
        || !ability.targets.is_empty()
    {
        return Err(bad());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(bad)?;
    let source = Register::new(0, ValueType::Target);
    let object = Register::new(1, ValueType::Object);
    let counter = Register::new(2, ValueType::Int);
    let power = Register::new(3, ValueType::Int);
    let zero = Register::new(4, ValueType::Int);
    let amount = Register::new(5, ValueType::Int);
    let expected = [
        Operation::ConstInt {
            out: counter,
            value: crate::CounterKind::Charge.runtime_tag(),
        },
        Operation::Query {
            out: power,
            kind: QueryKind::ObjectPower,
            inputs: vec![object],
        },
        Operation::ConstInt {
            out: zero,
            value: 0,
        },
        Operation::CheckedSubtractFloorZero {
            out: amount,
            left: power,
            right: zero,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs: vec![source, counter, amount],
        },
        Operation::Return,
    ];
    if program.parameters != [source, object] || program.operations != expected {
        return Err(bad());
    }
    if !include_reminder {
        return Ok(vec![RulesTextToken::Text("Station".to_owned())]);
    }
    let spacecraft = catalog
        .registries
        .subtypes
        .id_for("Spacecraft")
        .is_some_and(|id| face.type_line.subtypes.contains(&id));
    let planet = catalog
        .registries
        .subtypes
        .id_for("Planet")
        .is_some_and(|id| face.type_line.subtypes.contains(&id));
    let subject = match (spacecraft, planet) {
        (true, false) => "Spacecraft",
        (false, true) => "Planet",
        _ => return Err(bad()),
    };
    let mut animation = None;
    for id in face.abilities {
        let Some(stage) = catalog.ability(*id) else {
            return Err(bad());
        };
        for axis in &stage.static_contributions {
            let Some(program) = catalog.program(axis.program) else {
                return Err(bad());
            };
            let Ok(operations) = crate::decode_static_operations(program) else {
                continue;
            };
            if operations.iter().any(|operation| {
                matches!(
                    operation,
                    crate::StaticOperation::AnimateBasicLand { color: None, .. }
                )
            }) {
                let Some(condition) = axis.condition.as_ref() else {
                    return Err(bad());
                };
                let crate::PermanentSetQuantifier::SourceCounterCountAtLeast {
                    counter: crate::CounterKind::Charge,
                    count,
                } = condition.quantifier
                else {
                    return Err(bad());
                };
                if condition.negated || animation.replace(count).is_some() {
                    return Err(bad());
                }
            }
        }
    }
    let mut text = format!(
        "Station (Tap another creature you control: Put charge counters equal to its power on this {subject}. Station only as a sorcery."
    );
    if let Some(count) = animation {
        write!(text, " It's an artifact creature at {count}+.")
            .expect("writing to a string cannot fail");
    }
    text.push(')');
    Ok(vec![RulesTextToken::Text(text)])
}
