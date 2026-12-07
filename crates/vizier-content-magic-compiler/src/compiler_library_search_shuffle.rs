//! Lower a library shuffle with its owner bound independently of other effects.

use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    QueryKind, Register, ValueType,
};

use crate::{
    AbilityKind, AbilitySpec, EffectPlayer, EffectPrimitive, EffectSpec, TargetSpecPredicate,
};

pub(crate) fn operation(
    player: Register,
    excluded: Option<Register>,
    item_bound: u16,
) -> Operation {
    let mut inputs = vec![player];
    inputs.extend(excluded);
    Operation::ApplyAction {
        kind: ActionKind::ShuffleLibrary,
        inputs,
        continuation_slot: None,
        item_bound,
    }
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [EffectSpec::Primitive(EffectPrimitive::ShuffleRegion { region })] =
        spec.effects.as_slice()
    else {
        return None;
    };
    let kind = match spec.kind {
        AbilityKind::Activated | AbilityKind::Spell => ProgramKind::Resolution,
        AbilityKind::Triggered => ProgramKind::TriggerResolution,
        AbilityKind::Static => return None,
    };
    let mut required_capabilities =
        BTreeSet::from([Capability::CoreAction(ActionKind::ShuffleLibrary)]);
    let (parameter, player, mut operations) = match region.player {
        EffectPlayer::AbilityController if spec.targets.is_empty() => {
            let controller = Register::new(0, ValueType::Player);
            (controller, controller, Vec::new())
        }
        EffectPlayer::Target
            if spec.targets.as_slice()
                == [crate::ability_spec::one(TargetSpecPredicate::Player)] =>
        {
            let target = Register::new(0, ValueType::Target);
            let owner = Register::new(1, ValueType::Player);
            required_capabilities.extend([Capability::TargetValidation, Capability::StateQuery]);
            (
                target,
                owner,
                vec![
                    Operation::ValidateTarget {
                        target,
                        target_spec: 1,
                    },
                    Operation::Query {
                        out: owner,
                        kind: QueryKind::TargetController,
                        inputs: vec![target],
                    },
                ],
            )
        }
        _ => return None,
    };
    operations.extend([operation(player, None, 1), Operation::Return]);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![parameter],
        captures: Vec::new(),
        required_capabilities,
        operations,
    };
    if kind == ProgramKind::TriggerResolution && region.player == EffectPlayer::AbilityController {
        crate::compiler_trigger_controller_binding::bind(&mut program, parameter);
    }
    Some(program)
}
