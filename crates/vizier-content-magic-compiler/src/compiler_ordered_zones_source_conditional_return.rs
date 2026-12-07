use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    RegionKind, Register, ValueType,
};

use crate::EffectSpec;

pub(super) fn lower(effect: &EffectSpec) -> Option<Program> {
    matches!(effect, EffectSpec::ConditionalSourceGraveyardReturn).then(|| {
        let source = Register::new(0, ValueType::Target);
        let controller = Register::new(1, ValueType::Player);
        let battlefield = Register::new(2, ValueType::Region);
        Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::TriggerResolution,
            parameters: vec![source, controller],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([
                Capability::RegionQuery,
                Capability::PlayerDecision,
                Capability::CoreAction(ActionKind::MayMoveObject),
            ]),
            operations: vec![
                Operation::ResolveRegion {
                    out: battlefield,
                    kind: RegionKind::Battlefield,
                    owner: None,
                },
                Operation::ApplyAction {
                    kind: ActionKind::MayMoveObject,
                    inputs: vec![controller, source, battlefield, controller],
                    continuation_slot: Some(0),
                    item_bound: 1,
                },
                Operation::Return,
            ],
        }
    })
}
