use std::collections::BTreeSet;

use crate::{AbilityAst, EffectSpec, PermanentType, TargetSpecPredicate, ZoneMoveDestination};
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, IterationAuthority, Operation, Program,
    ProgramKind, QueryKind, Register, SelectorKind, ValueType,
};

pub(super) fn exile_artifact_group(count: u16) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            vec![crate::TargetSpec {
                count_binding: crate::TargetCountBinding::Fixed,
                minimum: count,
                maximum: count,
                predicate: TargetSpecPredicate::PermanentTypes(vec![PermanentType::Artifact]),
                distinct: true,
                chooser: crate::TargetChooser::AbilityController,
            }],
            vec![EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(
                ZoneMoveDestination::SharedRegion {
                    region: vizier_rules::RegionKind::Exile,
                    placement: crate::ZoneMovePlacement::Top,
                }
                .into(),
            ))],
            None,
        ),
        "spell.exile_multi_target_artifacts",
        "zone.exile_target_set",
    )
}

/// Lowers a fixed-size, distinct target set moving simultaneously to exile.
pub(super) fn lower_fixed_target_set(spec: &crate::AbilitySpec) -> Option<Program> {
    if spec.kind != crate::AbilityKind::Spell || spec.targets.len() != 1 {
        return None;
    }
    let target_spec = &spec.targets[0];
    if target_spec.minimum <= 1 || target_spec.minimum != target_spec.maximum {
        return None;
    }
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(crate::TargetMoveSpec {
            destination:
                crate::ZoneMoveDestination::SharedRegion {
                    region: vizier_rules::RegionKind::Exile,
                    placement: crate::ZoneMovePlacement::Top,
                },
            granted: None,
            optional: false,
            exile_on_departure: false,
        })),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let ability = Register::new(0, ValueType::Ability);
    let targets = Register::new(1, ValueType::TargetSet);
    let target = Register::new(2, ValueType::Target);
    let region = Register::new(3, ValueType::Region);
    let controller = Register::new(4, ValueType::Player);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::RegionQuery,
            Capability::StateQuery,
            Capability::ZoneMoveProposal,
        ]),
        operations: vec![
            Operation::Select {
                out: targets,
                selector: SelectorKind::LegalTargets,
                inputs: vec![ability],
                maximum: target_spec.maximum,
            },
            Operation::ResolveRegion {
                out: region,
                kind: vizier_rules::RegionKind::Exile,
                owner: None,
            },
            Operation::Simultaneous {
                maximum: target_spec.maximum,
                operations: vec![Operation::ForEach {
                    collection: targets,
                    item: target,
                    maximum: target_spec.maximum,
                    authority: IterationAuthority::FiniteCollection,
                    operations: vec![
                        Operation::Query {
                            out: controller,
                            kind: QueryKind::TargetController,
                            inputs: vec![target],
                        },
                        Operation::ProposeEvent {
                            kind: vizier_rules::ProposalKind::ZoneMove,
                            inputs: vec![target, region, controller],
                        },
                    ],
                }],
            },
            Operation::Return,
        ],
    })
}
