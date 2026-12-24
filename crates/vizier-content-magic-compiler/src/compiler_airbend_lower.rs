//! Airbend's optional choice and bounded targeting compose from ordinary IR.
use crate::{AbilityKind, AbilitySpec, EffectSpec};
use vizier_rules::{
    ActionKind, Capability, DecisionKind, IterationAuthority, Operation, Program, ProgramKind,
    Register, SelectorKind, ValueType,
};

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [EffectSpec::Airbend { optional }] = spec.effects.as_slice() else {
        return None;
    };
    program(spec.kind, &spec.targets, *optional)
}

pub(crate) fn program(
    kind: AbilityKind,
    announced: &[crate::TargetSpec],
    optional: bool,
) -> Option<Program> {
    let target = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let targets = Register::new(2, ValueType::TargetSet);
    let object = Register::new(3, ValueType::Object);
    let controller = Register::new(4, ValueType::Player);
    let options = Register::new(5, ValueType::DecisionOptionSet);
    let answer = Register::new(6, ValueType::Bool);
    let mut program = Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: if kind == AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::from([
            Capability::TargetValidation,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::Airbend),
        ]),
        operations: Vec::new(),
    };
    let action = Operation::ApplyAction {
        kind: ActionKind::Airbend,
        inputs: vec![target],
        continuation_slot: None,
        item_bound: 1,
    };
    if optional {
        if kind != AbilityKind::Triggered || !announced.is_empty() {
            return None;
        }
        program.parameters = vec![object, controller];
        program
            .required_capabilities
            .extend([Capability::CandidateSelection, Capability::PlayerDecision]);
        program.operations.extend([
            Operation::AsTarget {
                out: target,
                input: object,
            },
            Operation::ValidateTarget {
                target,
                target_spec: vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC,
            },
            Operation::Select {
                out: options,
                selector: SelectorKind::BooleanOptions,
                inputs: Vec::new(),
                maximum: 2,
            },
            Operation::Choose {
                out: answer,
                player: controller,
                options,
                kind: DecisionKind::Boolean,
                continuation_slot: 0,
                maximum: 1,
            },
            Operation::If {
                condition: answer,
                then_operations: vec![action],
                else_operations: Vec::new(),
            },
        ]);
    } else {
        let [target_spec] = announced else {
            return None;
        };
        if target_spec.minimum == 1 && target_spec.maximum == 1 {
            program.parameters.push(target);
            program.operations.extend([
                Operation::ValidateTarget {
                    target,
                    target_spec: 1,
                },
                action,
            ]);
        } else {
            program.parameters.push(ability);
            program
                .required_capabilities
                .remove(&Capability::TargetValidation);
            program
                .required_capabilities
                .insert(Capability::CandidateSelection);
            program.operations.extend([
                Operation::Select {
                    out: targets,
                    selector: SelectorKind::LegalTargets,
                    inputs: vec![ability],
                    maximum: target_spec.maximum,
                },
                Operation::ForEach {
                    collection: targets,
                    item: target,
                    maximum: target_spec.maximum,
                    authority: IterationAuthority::FiniteCollection,
                    operations: vec![action],
                },
            ]);
        }
    }
    program.operations.push(Operation::Return);
    Some(program)
}
