//! All printed cloak sources lower to the same typed action and contract.
use crate::ability_spec::{CloakSpec, ManifestSource};
use crate::{AbilityKind, AbilitySpec, EffectSpec};
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, CloakProcedure, Operation, Program, ProgramKind, QueryKind, RegionKind,
    Register, SelectorKind, ValueType,
};

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [EffectSpec::Cloak(instruction)] = spec.effects.as_slice() else {
        return None;
    };
    program(instruction, spec.kind)
}

pub(crate) fn program(instruction: &CloakSpec, kind: AbilityKind) -> Option<Program> {
    let player = Register::new(0, ValueType::Player);
    let cards = Register::new(1, ValueType::ObjectSet);
    let target = Register::new(2, ValueType::Target);
    let scalar = Register::new(3, ValueType::Int);
    let region = Register::new(4, ValueType::Region);
    let mode = Register::new(5, ValueType::Int);
    let amount = Register::new(6, ValueType::Int);
    let tapped = Register::new(7, ValueType::Bool);
    let object = Register::new(8, ValueType::Object);
    let mut parameters = vec![player, cards];
    let mut operations = Vec::new();
    let mut capabilities = BTreeSet::from([
        Capability::CoreAction(ActionKind::Cloak),
        Capability::ZoneMoveProposal,
        Capability::PlayerDecision,
        Capability::RegionQuery,
        Capability::CandidateSelection,
    ]);
    let (procedure, count, bound, enters_tapped) = match instruction {
        CloakSpec::Cards {
            source: ManifestSource::Hand,
            count: 1,
        } => (CloakProcedure::Hand, 1, 1, false),
        CloakSpec::Cards {
            source: ManifestSource::LibraryTop,
            count,
        } if *count > 0 && *count <= 32 => {
            parameters = vec![player];
            operations.extend([
                Operation::ResolveRegion {
                    out: region,
                    kind: RegionKind::Library,
                    owner: Some(player),
                },
                Operation::ConstInt {
                    out: scalar,
                    value: i64::from(*count),
                },
                Operation::Select {
                    out: cards,
                    selector: SelectorKind::TopObjectsInRegion,
                    inputs: vec![region, scalar],
                    maximum: *count,
                },
            ]);
            (CloakProcedure::Cards, *count, *count, false)
        }
        CloakSpec::InspectedLibraryTop { look, take }
            if *take > 0 && *take <= *look && *look <= 32 =>
        {
            (CloakProcedure::InspectedLibraryTop, *take, *look, false)
        }
        CloakSpec::TargetAndLibrary { count, tapped } if *count < 32 => {
            parameters = vec![player, target];
            capabilities.extend([Capability::TargetValidation, Capability::StateQuery]);
            operations.extend([
                Operation::ValidateTarget {
                    target,
                    target_spec: 1,
                },
                Operation::Query {
                    out: object,
                    kind: QueryKind::TargetObject,
                    inputs: vec![target],
                },
                Operation::AsObjectSet {
                    out: cards,
                    input: object,
                },
            ]);
            (
                CloakProcedure::TargetAndLibrary,
                *count,
                *count + 1,
                *tapped,
            )
        }
        CloakSpec::DisguiseSubset => (
            CloakProcedure::DisguiseSubset,
            0,
            vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            false,
        ),
        _ => return None,
    };
    operations.extend([
        Operation::ConstInt {
            out: mode,
            value: procedure.tag(),
        },
        Operation::ConstInt {
            out: amount,
            value: i64::from(count),
        },
        Operation::ConstBool {
            out: tapped,
            value: enters_tapped,
        },
        Operation::ApplyAction {
            kind: ActionKind::Cloak,
            inputs: vec![cards, player, mode, amount, tapped],
            continuation_slot: Some(0),
            item_bound: bound,
        },
        Operation::Return,
    ]);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: if kind == AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters,
        captures: Vec::new(),
        required_capabilities: capabilities,
        operations,
    })
}
