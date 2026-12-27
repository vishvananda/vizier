//! Typed selected-set reveal and a single scaled life-change proposal.
use std::collections::BTreeSet;
use vizier_rules::{
    Capability, Operation, Program, ProgramKind, ProposalKind, QueryKind, Register, SelectorKind,
    ValueType,
};

#[must_use]
pub fn program(color: crate::ManaColor, per_symbol: i64) -> Program {
    let player = Register::new(0, ValueType::Player);
    let objects = Register::new(1, ValueType::ObjectSet);
    let viewers = Register::new(2, ValueType::PlayerSet);
    let color_reg = Register::new(3, ValueType::Int);
    let symbols = Register::new(4, ValueType::Int);
    let factor = Register::new(5, ValueType::Int);
    let life = Register::new(6, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player, objects],
        captures: vec![],
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::RevealProposal,
            Capability::StateQuery,
            Capability::LifeChangeProposal,
        ]),
        operations: vec![
            Operation::Select {
                out: viewers,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: vec![],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Reveal,
                inputs: vec![objects, viewers],
            },
            Operation::ConstInt {
                out: color_reg,
                value: i64::from(color.runtime_bit()),
            },
            Operation::Query {
                out: symbols,
                kind: QueryKind::ObjectSetManaSymbols,
                inputs: vec![objects, color_reg],
            },
            Operation::ConstInt {
                out: factor,
                value: per_symbol,
            },
            Operation::CheckedMultiply {
                out: life,
                left: symbols,
                right: factor,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![player, life],
            },
            Operation::Return,
        ],
    }
}

/// Decode only this complete data flow; changed recipients or extra effects fail closed.
#[must_use]
pub fn decode(program_value: &Program) -> Option<(crate::ManaColor, i64)> {
    let Operation::ConstInt { value: color, .. } = program_value.operations.get(2)? else {
        return None;
    };
    let color = crate::ManaColor::from_runtime_bit(u8::try_from(*color).ok()?)?;
    let Operation::ConstInt { value: factor, .. } = program_value.operations.get(4)? else {
        return None;
    };
    (*factor > 0 && *program_value == program(color, *factor)).then_some((color, *factor))
}

#[must_use]
pub fn valid_staging(
    ability: &crate::AbilityDefinition,
    catalog: &crate::DefinitionCatalog,
) -> bool {
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id));
    if program
        .and_then(|program| crate::bound_library_choice::choice(ability, program))
        .is_some_and(|choice| choice.maximum > 1)
    {
        return true;
    }
    // A program without a choice of its own cards only reads the symbols of
    // a set that an earlier instruction of the resolution named.
    if ability.resolution_object_choice.is_none() {
        return crate::validate::valid_dynamic_resolution_staging(ability);
    }
    if program.is_none_or(|program| {
        !program.operations.iter().any(|op| {
            matches!(
                op,
                Operation::Query {
                    kind: QueryKind::ObjectSetManaSymbols,
                    ..
                }
            )
        })
    }) {
        return crate::validate::valid_dynamic_resolution_staging(ability);
    }
    let Some(choice) = ability.resolution_object_choice.as_ref() else {
        return false;
    };
    program.and_then(decode).is_some()
        && ability.kind == crate::AbilityKind::Spell
        && ability.targets.is_empty()
        && ability.resolution_payment.is_none()
        && ability.resolution_sacrifice.is_none()
        && ability.mode_choice.is_none()
        && ability.resolution_objects.is_empty()
        && choice.minimum == 0
        && choice.maximum == vizier_rules::MAXIMUM_BOUNDED_ITEMS
        && choice.reveal
        && choice.source_player == crate::TriggerPlayer::AbilityController
        && choice.chooser == crate::TriggerPlayer::AbilityController
        && choice.predicate
            == (crate::TargetPredicate::ZoneCards {
                zone: crate::AbilityZone::Hand,
                card_types: vec![],
                required_supertypes: vec![],
                required_subtypes: vec![],
            })
}
