use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, IterationAuthority, MAXIMUM_BOUNDED_ITEMS,
    Operation, Program, ProgramKind, ProposalKind, RegionKind, Register, SelectorKind, ValueType,
};

use crate::{EffectPlayer, EffectSpec, ZoneMoveDestination, ZoneMovePlacement};

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::Primitive(crate::EffectPrimitive::MoveObjectSet {
        choice: vizier_content_text::effect::ObjectSetChoice::All,
        selection:
            crate::MagicMovementSetSelection {
                selector,
                object_owner: None,
            },
        destination:
            ZoneMoveDestination::SharedRegion {
                region: RegionKind::Exile,
                placement: ZoneMovePlacement::Top,
            },
    }) = effect
    else {
        return None;
    };
    (selector.region == RegionKind::Graveyard
        && selector.region_owner == Some(EffectPlayer::Target)
        && selector.color.is_none()
        && !selector.color_negated
        && selector.permanent_types.is_empty()
        && selector.controller.is_none()
        && selector.owner.is_none()
        && selector.required_subtypes.is_empty()
        && selector.excluded_subtypes.is_empty()
        && selector.excluded_keywords.is_empty()
        && !selector.nontoken
        && selector.tapped.is_none()
        && selector.original_expansion.is_none()
        && !selector.exclude_source)
        .then(program)
}

fn program() -> Program {
    let player = Register::new(0, ValueType::Player);
    let graveyard = Register::new(1, ValueType::Region);
    let objects = Register::new(2, ValueType::ObjectSet);
    let exile = Register::new(3, ValueType::Region);
    let object = Register::new(4, ValueType::Object);
    let target = Register::new(5, ValueType::Target);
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
                out: graveyard,
                kind: RegionKind::Graveyard,
                owner: Some(player),
            },
            Operation::Select {
                out: objects,
                selector: SelectorKind::ObjectsInRegion,
                inputs: vec![graveyard],
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ResolveRegion {
                out: exile,
                kind: RegionKind::Exile,
                owner: None,
            },
            Operation::Simultaneous {
                maximum: MAXIMUM_BOUNDED_ITEMS,
                operations: vec![Operation::ForEach {
                    collection: objects,
                    item: object,
                    maximum: MAXIMUM_BOUNDED_ITEMS,
                    authority: IterationAuthority::FiniteCollection,
                    operations: vec![
                        Operation::AsTarget {
                            out: target,
                            input: object,
                        },
                        Operation::ProposeEvent {
                            kind: ProposalKind::ZoneMove,
                            inputs: vec![target, exile, player],
                        },
                    ],
                }],
            },
            Operation::Return,
        ],
    }
}
