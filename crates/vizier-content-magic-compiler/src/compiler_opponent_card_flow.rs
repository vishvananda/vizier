//! Group card flow composes the existing single-player mill and discard owners.
use crate::{AbilityKind, EffectRecipient, EffectSpec};
use vizier_rules::{
    Capability, IterationAuthority, Operation, Program, QueryKind, Register, SelectorKind,
    ValueType,
};

pub(crate) fn lower(effect: &EffectSpec) -> Option<Program> {
    let single = match effect {
        EffectSpec::Primitive(crate::EffectPrimitive::Mill {
            count,
            recipient: EffectRecipient::OpponentsOfAbilityController,
        }) => EffectSpec::Primitive(crate::EffectPrimitive::Mill {
            count: count.clone(),
            recipient: EffectRecipient::AbilityController,
        }),
        EffectSpec::Primitive(crate::EffectPrimitive::ChosenDiscard {
            count,
            player: EffectRecipient::OpponentsOfAbilityController,
            chooser: EffectRecipient::OpponentsOfAbilityController,
        }) => EffectSpec::Primitive(crate::EffectPrimitive::ChosenDiscard {
            count: count.clone(),
            player: EffectRecipient::TriggerEventPlayer,
            chooser: EffectRecipient::TriggerEventPlayer,
        }),
        _ => return None,
    };
    let mut program = crate::compiler_ordered_zones::lower_effect(&single)
        .or_else(|| crate::compiler_discard::lower_effect(&single, AbilityKind::Triggered))?;
    let controller = Register::new(0, ValueType::Player);
    let players = Register::new(1, ValueType::PlayerSet);
    let player = Register::new(2, ValueType::Player);
    let opponent = Register::new(3, ValueType::Bool);
    let parameter = *program.parameters.first()?;
    if program.parameters != [parameter] {
        return None;
    }
    program.operations.pop();
    crate::compiler_program_remap::operations(
        &mut program.operations,
        &|r| {
            if r == parameter {
                player
            } else {
                Register::new(r.index + 4, r.value_type)
            }
        },
        0,
    );
    program.operations = vec![
        Operation::Select {
            out: players,
            selector: SelectorKind::PlayersInTurnOrder,
            inputs: vec![],
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::ForEach {
            collection: players,
            item: player,
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            authority: IterationAuthority::FiniteCollection,
            operations: vec![
                Operation::Query {
                    out: opponent,
                    kind: QueryKind::PlayersAreOpponents,
                    inputs: vec![controller, player],
                },
                Operation::If {
                    condition: opponent,
                    then_operations: program.operations,
                    else_operations: vec![],
                },
            ],
        },
        Operation::Return,
    ];
    program.parameters = vec![controller];
    program
        .required_capabilities
        .extend([Capability::CandidateSelection, Capability::StateQuery]);
    Some(program)
}
