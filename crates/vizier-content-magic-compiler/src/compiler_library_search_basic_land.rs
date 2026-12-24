//! Self-contained library searches can compose with other modal instructions.
use crate::{EffectSpec, LibrarySearchPlan, ZoneMoveDestination};
use std::collections::BTreeSet;
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

pub(super) fn lower(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::Primitive(crate::EffectPrimitive::SearchRegion {
        plan: LibrarySearchPlan::BasicLandToBattlefield { tapped },
        destination: ZoneMoveDestination::SourceControllerBattlefield,
        optional: false,
    }) = effect
    else {
        return None;
    };
    let player = Register::new(0, ValueType::Player);
    let tapped_register = Register::new(1, ValueType::Bool);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::SearchBasicLandToBattlefield),
            Capability::CoreAction(ActionKind::ShuffleLibrary),
        ]),
        operations: vec![
            Operation::ConstBool {
                out: tapped_register,
                value: *tapped,
            },
            Operation::ApplyAction {
                kind: ActionKind::SearchBasicLandToBattlefield,
                inputs: vec![player, tapped_register],
                continuation_slot: Some(0),
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ApplyAction {
                kind: ActionKind::ShuffleLibrary,
                inputs: vec![player],
                continuation_slot: None,
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    })
}
