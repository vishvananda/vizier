use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    RegionKind, Register, ValueType,
};

use crate::ability_spec::{AbilitySpec, EffectPlayer, EffectSpec};
use crate::{ZoneMoveDestination, ZoneMovePlacement};

pub(super) fn lower_effects(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::ReorderRegionTop {
            count,
            destination:
                Some(ZoneMoveDestination::PlayerRegion {
                    region: RegionKind::Hand,
                    player: EffectPlayer::AbilityController,
                    placement: ZoneMovePlacement::Top,
                }),
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let count_value = *count;
    let controller = Register::new(0, ValueType::Player);
    let library = Register::new(1, ValueType::Region);
    let hand = Register::new(2, ValueType::Region);
    let count = Register::new(3, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::CoreAction(ActionKind::ReorderRegionTop),
        ]),
        operations: vec![
            Operation::ResolveRegion {
                out: library,
                kind: RegionKind::Library,
                owner: Some(controller),
            },
            Operation::ResolveRegion {
                out: hand,
                kind: RegionKind::Hand,
                owner: Some(controller),
            },
            Operation::ConstInt {
                out: count,
                value: i64::from(count_value),
            },
            Operation::ApplyAction {
                kind: ActionKind::ReorderRegionTop,
                inputs: vec![controller, library, count, hand],
                continuation_slot: Some(0),
                item_bound: count_value,
            },
            Operation::Return,
        ],
    })
}
