use std::collections::BTreeSet;

use crate::{
    ActionKind, ActionSuspension, ActionVisibility, AnchorWord, CONTINUATION_VERSION, Capability,
    CaptureKind, CaptureSpec, EntryValueKind, IR_VERSION, ListedTypes, NativeRegistry, Operation,
    Program, ProgramKind, Register, ValueType, verify,
};

fn entry_program() -> Program {
    let mut operations = Vec::new();
    for (index, value) in [
        EntryValueKind::BasicLandType,
        EntryValueKind::Opponent,
        EntryValueKind::Color,
    ]
    .into_iter()
    .enumerate()
    {
        let index = u16::try_from(index).unwrap();
        let domain = Register::new(index, ValueType::EntryValueDomain);
        operations.extend([
            Operation::ConstEntryValueDomain { out: domain, value },
            Operation::ApplyAction {
                kind: ActionKind::ChooseEntryValue,
                inputs: vec![domain],
                continuation_slot: Some(index),
                item_bound: 1,
            },
        ]);
    }
    operations.extend([
        Operation::ApplyAction {
            kind: ActionKind::ChooseEntryCharacteristics,
            inputs: Vec::new(),
            continuation_slot: Some(3),
            item_bound: 1,
        },
        Operation::Return,
    ]);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::ChooseEntryValue),
            Capability::CoreAction(ActionKind::ChooseEntryCharacteristics),
        ]),
        operations,
    }
}

#[test]
fn entry_decision_actions_verify_exact_contracts() {
    let report =
        verify(&entry_program(), &NativeRegistry::default()).expect("typed entry decisions");
    assert_eq!(report.register_count, 3);
    assert_eq!(report.continuation_count, 4);
    for kind in [
        ActionKind::ChooseEntryValue,
        ActionKind::ChooseEntryCharacteristics,
    ] {
        let contract = kind.contract();
        let inputs: &[ValueType] = if kind == ActionKind::ChooseEntryValue {
            &[ValueType::EntryValueDomain]
        } else {
            &[]
        };
        assert_eq!(contract.inputs, inputs);
        assert_eq!(contract.allowed_program_kinds, &[ProgramKind::Replacement]);
        assert_eq!(contract.visibility, ActionVisibility::Public);
        assert_eq!(contract.suspension, ActionSuspension::TypedContinuation);
        assert_eq!(
            contract.required_capabilities,
            &[Capability::CandidateSelection, Capability::PlayerDecision]
        );
    }
}

#[test]
fn entry_domains_require_typed_constants_and_reject_unpersistable_inputs() {
    for change in 0..8 {
        let mut program = entry_program();
        match change {
            0 => program
                .parameters
                .push(Register::new(10, ValueType::EntryValueDomain)),
            1 => program.captures.push(CaptureSpec {
                tag: 0,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::EntryValueDomain,
            }),
            2 => {
                program.operations[0] = Operation::ConstInt {
                    out: Register::new(0, ValueType::Int),
                    value: 1,
                }
            }
            3 => {
                program.operations.remove(0);
            }
            4 => program.kind = ProgramKind::Resolution,
            5 => {
                program
                    .required_capabilities
                    .remove(&Capability::PlayerDecision);
            }
            6 => {
                let Operation::ApplyAction {
                    continuation_slot, ..
                } = &mut program.operations[1]
                else {
                    unreachable!();
                };
                *continuation_slot = None;
            }
            7 => {
                program.operations[0] = Operation::ConstEntryValueDomain {
                    out: Register::new(0, ValueType::Int),
                    value: EntryValueKind::Color,
                }
            }
            _ => unreachable!(),
        }
        assert!(
            verify(&program, &NativeRegistry::default()).is_err(),
            "change {change}"
        );
    }
    for value in [
        EntryValueKind::Opponent,
        EntryValueKind::Color,
        EntryValueKind::CreatureType,
        EntryValueKind::CardType,
        EntryValueKind::BasicLandType,
        EntryValueKind::ColorExceptWhite,
        EntryValueKind::ColorExceptBlue,
        EntryValueKind::ColorExceptBlack,
        EntryValueKind::ColorExceptRed,
        EntryValueKind::ColorExceptGreen,
        EntryValueKind::Player,
        EntryValueKind::LookedAtOpponent,
        EntryValueKind::AnchorWords {
            first: AnchorWord::Abzan,
            second: AnchorWord::Abzan,
        },
        EntryValueKind::AnchorWords {
            first: AnchorWord::Temur,
            second: AnchorWord::Temur,
        },
    ]
    .into_iter()
    .chain(ListedTypes::ALL.into_iter().map(EntryValueKind::Listed))
    {
        assert_eq!(EntryValueKind::from_tag(value.tag()), Some(value));
    }
    for unknown in [0, 255] {
        assert_eq!(EntryValueKind::from_tag(unknown), None);
    }
}
