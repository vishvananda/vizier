//! Numeric devour compiles to a typed as-enters replacement, never a trigger.
use std::collections::BTreeSet;
use vizier_content_magic::DevourQuality;
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

pub(super) fn program(multiplier: u32) -> Program {
    let incoming = Register::new(0, ValueType::Target);
    let count = Register::new(1, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: vec![incoming],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(ActionKind::Devour),
            Capability::PlayerDecision,
            Capability::ZoneMoveProposal,
            Capability::CounterChangeProposal,
        ]),
        operations: vec![
            Operation::ConstInt {
                out: count,
                value: i64::from(multiplier),
            },
            Operation::ApplyAction {
                kind: ActionKind::Devour,
                inputs: vec![incoming, count],
                continuation_slot: Some(0),
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}

/// Devour of a quality other than creature.
pub(super) fn named_program(multiplier: u32, quality: DevourQuality) -> Program {
    let incoming = Register::new(0, ValueType::Target);
    let count = Register::new(1, ValueType::Int);
    let named = Register::new(2, ValueType::Int);
    let mut program = program(multiplier);
    program
        .required_capabilities
        .remove(&Capability::CoreAction(ActionKind::Devour));
    program
        .required_capabilities
        .insert(Capability::CoreAction(ActionKind::DevourNamed));
    program.operations = vec![
        Operation::ConstInt {
            out: count,
            value: i64::from(multiplier),
        },
        Operation::ConstInt {
            out: named,
            value: quality.code(),
        },
        Operation::ApplyAction {
            kind: ActionKind::DevourNamed,
            inputs: vec![incoming, count, named],
            continuation_slot: Some(0),
            item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ];
    program
}

/// "Devour X, where X is the number of creatures devoured this way": the
/// permanent enters with that many counters for each creature devoured.
pub(super) fn per_devoured_program() -> Program {
    let incoming = Register::new(0, ValueType::Target);
    let mut program = program(0);
    program
        .required_capabilities
        .remove(&Capability::CoreAction(ActionKind::Devour));
    program
        .required_capabilities
        .insert(Capability::CoreAction(ActionKind::DevourPerDevoured));
    program.operations = vec![
        Operation::ApplyAction {
            kind: ActionKind::DevourPerDevoured,
            inputs: vec![incoming],
            continuation_slot: Some(0),
            item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ];
    program
}

/// "As this enters, ..." with an operation whose result counts the +1/+1
/// counters that the permanent enters with.
pub(super) fn result_program(result: vizier_content_magic::EntryResult, each: u32) -> Program {
    let incoming = Register::new(0, ValueType::Target);
    let source = Register::new(1, ValueType::Int);
    let number = Register::new(2, ValueType::Int);
    let counted = Register::new(3, ValueType::Int);
    let mut program = program(0);
    program.required_capabilities = BTreeSet::from([
        Capability::CoreAction(ActionKind::EntryResult),
        Capability::PlayerDecision,
        Capability::ZoneMoveProposal,
        Capability::CounterChangeProposal,
    ]);
    let (code, value) = result.code();
    program.operations = vec![
        Operation::ConstInt {
            out: source,
            value: code,
        },
        Operation::ConstInt { out: number, value },
        Operation::ConstInt {
            out: counted,
            value: i64::from(each),
        },
        Operation::ApplyAction {
            kind: ActionKind::EntryResult,
            inputs: vec![incoming, source, number, counted],
            continuation_slot: Some(0),
            item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ];
    program
}

/// "As this enters, exile cards from your graveyard."
pub(super) fn exile_program(cards: vizier_content_magic::EntryExiledCards, one: bool) -> Program {
    let incoming = Register::new(0, ValueType::Target);
    let kind = Register::new(1, ValueType::Int);
    let count = Register::new(2, ValueType::Int);
    let mut program = program(0);
    program.required_capabilities = BTreeSet::from([
        Capability::CoreAction(ActionKind::EntryExileCards),
        Capability::PlayerDecision,
        Capability::ZoneMoveProposal,
    ]);
    program.operations = vec![
        Operation::ConstInt {
            out: kind,
            value: cards.code(),
        },
        Operation::ConstInt {
            out: count,
            value: i64::from(one),
        },
        Operation::ApplyAction {
            kind: ActionKind::EntryExileCards,
            inputs: vec![incoming, kind, count],
            continuation_slot: Some(0),
            item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ];
    program
}

pub(super) fn validate_source_keyword(
    card: &crate::source::NormalizedCard,
    abilities: &[crate::CompiledAbility],
    coverage: &mut crate::CardCoverage,
) {
    if card
        .keywords
        .iter()
        .any(|keyword| keyword.eq_ignore_ascii_case("Devour"))
        && !abilities.iter().any(|ability| {
            matches!(
                ability.mechanic_id.as_str(),
                "devour.entry" | "devour.entry.read"
            )
        })
    {
        coverage.diagnostics.push(crate::Diagnostic {
            reason: crate::UnsupportedReason::UnsupportedKeyword,
            face: None,
            ability: None,
            source_start: 0,
            source_end: 6,
            detail: "Devour requires its printed numeric multiplier".to_owned(),
        });
    }
}

#[cfg(test)]
#[path = "compiler_devour_tests.rs"]
pub(crate) mod tests;
