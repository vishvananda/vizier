use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, MAXIMUM_BOUNDED_ITEMS, Operation,
    Program, ProgramKind, RegionKind, Register, ValueType,
};

use crate::ability_spec::EffectSpec;
use crate::{AbilityKind, AbilitySpec, TargetSpecPredicate};

pub(super) fn lower_reorder_effects(spec: &AbilitySpec) -> Option<Program> {
    let (count, may_shuffle) = match spec.effects.as_slice() {
        [
            EffectSpec::ReorderRegionTop {
                count,
                destination: None,
            },
        ] => (*count, false),
        [
            EffectSpec::ReorderRegionTop {
                count,
                destination: None,
            },
            EffectSpec::MayShuffleTargetLibrary,
        ] => (*count, true),
        _ => return None,
    };
    if !(1..=MAXIMUM_BOUNDED_ITEMS).contains(&count) {
        return None;
    }
    let owner = Register::new(0, ValueType::Player);
    let controller = match spec.targets.as_slice() {
        [] if !may_shuffle => owner,
        [target]
            if target.minimum == 1
                && target.maximum == 1
                && target.predicate == TargetSpecPredicate::Player =>
        {
            Register::new(1, ValueType::Player)
        }
        _ => return None,
    };
    let kind = match spec.kind {
        AbilityKind::Spell | AbilityKind::Activated => ProgramKind::Resolution,
        AbilityKind::Triggered if !may_shuffle => ProgramKind::TriggerResolution,
        AbilityKind::Triggered | AbilityKind::Static => return None,
    };
    let library = Register::new(2, ValueType::Region);
    let count_register = Register::new(3, ValueType::Int);
    let mut required_capabilities = BTreeSet::from([
        Capability::CandidateSelection,
        Capability::PlayerDecision,
        Capability::RegionQuery,
        Capability::CoreAction(ActionKind::InspectLibraryTop),
        Capability::CoreAction(ActionKind::ReorderRegionTop),
    ]);
    if may_shuffle {
        required_capabilities.insert(Capability::CoreAction(ActionKind::MayShuffleLibrary));
    }
    let mut operations = Vec::new();
    if kind == ProgramKind::TriggerResolution && owner != controller {
        required_capabilities.insert(Capability::TargetValidation);
        operations.push(Operation::ValidateTarget {
            target: owner,
            target_spec: 1,
        });
    }
    operations.extend([
        Operation::ResolveRegion {
            out: library,
            kind: RegionKind::Library,
            owner: Some(owner),
        },
        Operation::ConstInt {
            out: count_register,
            value: i64::from(count),
        },
        Operation::ApplyAction {
            kind: ActionKind::InspectLibraryTop,
            inputs: vec![controller, owner, count_register],
            continuation_slot: None,
            item_bound: count,
        },
        Operation::ApplyAction {
            kind: ActionKind::ReorderRegionTop,
            inputs: vec![controller, library, count_register],
            continuation_slot: Some(0),
            item_bound: count,
        },
    ]);
    if may_shuffle {
        operations.push(Operation::ApplyAction {
            kind: ActionKind::MayShuffleLibrary,
            inputs: vec![controller, owner],
            continuation_slot: Some(1),
            item_bound: 1,
        });
    }
    operations.push(Operation::Return);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: if owner == controller {
            vec![controller]
        } else {
            vec![owner, controller]
        },
        captures: Vec::new(),
        required_capabilities,
        operations,
    })
}

pub(super) fn lower_look_then_shuffle_effects(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Inspect(crate::InspectionSubject::LibraryTop {
            owner: crate::EffectPlayer::Target,
            count,
        }),
        EffectSpec::MayShuffleTargetLibrary,
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != AbilityKind::Spell || spec.targets.len() != 1 {
        return None;
    }
    let mut program =
        super::library_top::lower_look_at_library_top(*count, true, ProgramKind::Resolution)?;
    let [owner, viewer] = program.parameters.as_slice() else {
        return None;
    };
    program.required_capabilities.extend([
        Capability::PlayerDecision,
        Capability::CoreAction(ActionKind::MayShuffleLibrary),
    ]);
    program.operations.insert(
        program.operations.len() - 1,
        Operation::ApplyAction {
            kind: ActionKind::MayShuffleLibrary,
            inputs: vec![*viewer, *owner],
            continuation_slot: Some(0),
            item_bound: 1,
        },
    );
    Some(program)
}
