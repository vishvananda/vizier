use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, IterationAuthority, MAXIMUM_BOUNDED_ITEMS,
    Operation, Program, ProgramKind, ProposalKind, RegionKind, Register, SelectorKind, ValueType,
};

use crate::ability_spec::ObjectSetSelector;

pub(super) fn move_owned_object_set_to_hand_program(selector: &ObjectSetSelector) -> Program {
    let player = Register::new(0, ValueType::Player);
    let battlefield = Register::new(1, ValueType::Region);
    let card_types = Register::new(2, ValueType::Int);
    let typed_objects = Register::new(3, ValueType::ObjectSet);
    let owned_objects = Register::new(4, ValueType::ObjectSet);
    let hand = Register::new(5, ValueType::Region);
    let object = Register::new(6, ValueType::Object);
    let object_target = Register::new(7, ValueType::Target);
    let card_type_mask = selector
        .permanent_types
        .iter()
        .fold(0_u32, |mask, card_type| {
            mask | u32::from(card_type.runtime_bit())
        });
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CandidateSelection,
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target: player,
                target_spec: 1,
            },
            Operation::ResolveRegion {
                out: battlefield,
                kind: RegionKind::Battlefield,
                owner: None,
            },
            Operation::ConstInt {
                out: card_types,
                value: i64::from(card_type_mask),
            },
            Operation::Select {
                out: typed_objects,
                selector: SelectorKind::ObjectsInRegionByCardType,
                inputs: vec![battlefield, card_types],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Select {
                out: owned_objects,
                selector: SelectorKind::ObjectsInSetOwnedByPlayer,
                inputs: vec![typed_objects, player],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ResolveRegion {
                out: hand,
                kind: RegionKind::Hand,
                owner: Some(player),
            },
            Operation::Simultaneous {
                maximum: MAXIMUM_BOUNDED_ITEMS,
                operations: vec![Operation::ForEach {
                    collection: owned_objects,
                    item: object,
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                    authority: IterationAuthority::FiniteCollection,
                    operations: vec![
                        Operation::AsTarget {
                            out: object_target,
                            input: object,
                        },
                        Operation::ProposeEvent {
                            kind: ProposalKind::ZoneMove,
                            inputs: vec![object_target, hand, player],
                        },
                    ],
                }],
            },
            Operation::Return,
        ],
    }
}
