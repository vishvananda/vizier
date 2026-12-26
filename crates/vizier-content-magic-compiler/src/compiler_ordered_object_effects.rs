use crate::{
    AbilityKind, AbilitySpec, CounterChangeAmount, EffectPrimitive, EffectRecipient, EffectSpec,
    ResolutionNumberExpression,
};
use vizier_rules::{Capability, Operation, Program, ProgramKind, Register, ValueType};

#[path = "compiler_ordered_target_set.rs"]
mod target_set;

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let kind = match spec.kind {
        AbilityKind::Activated | AbilityKind::Spell => ProgramKind::Resolution,
        AbilityKind::Triggered => ProgramKind::TriggerResolution,
        AbilityKind::Static => return None,
    };
    if spec.duration.is_some()
        || spec.resolution_payment.is_some()
        || spec.resolution_sacrifice.is_some()
        || spec.resolution_object_choice.is_some()
    {
        return None;
    }
    if let [group] = spec.targets.as_slice()
        && group.distinct
        && spec
            .effects
            .iter()
            .any(EffectSpec::uses_announced_target_set)
    {
        let maximum = match group.chooser {
            crate::TargetChooser::AbilityController => group.maximum,
            // The target declaration bounds each occurrence. Resolution
            // consumes the legal targets of all expanded occurrences.
            crate::TargetChooser::AbilityControllerForEachOpponent
            | crate::TargetChooser::AbilityControllerForEachPlayer => {
                vizier_rules::MAXIMUM_BOUNDED_ITEMS
            }
            crate::TargetChooser::OpponentChosenByAbilityController
            | crate::TargetChooser::EventPlayer
            | crate::TargetChooser::EventObjectController
            | crate::TargetChooser::DefendingPlayer
            | crate::TargetChooser::Random
            | crate::TargetChooser::ControllerOfFirstTarget => return None,
        };
        return target_set::lower(spec, kind, maximum);
    }
    if spec.effects.len() < 2 {
        return None;
    }
    let announced = match spec.targets.as_slice() {
        [] if spec.kind != AbilityKind::Spell => false,
        [group]
            if spec.additional_costs.is_empty()
                && group.minimum == 1
                && group.maximum == 1
                && group.distinct =>
        {
            true
        }
        _ => return None,
    };
    let mut program =
        crate::compiler_program_sequence::sequence_with(spec, |leaf| lower_leaf(leaf, announced))?;
    program.kind = kind;
    if announced {
        validate_announced_target(&mut program)?;
    }
    Some(program)
}

// Older typed inputs use the scalar recipient for this effect even when their
// one target group can announce several objects.
pub(crate) fn lower_ranged_tap(spec: &AbilitySpec, maximum: u16) -> Option<Program> {
    let [
        EffectSpec::SetTapped {
            tapped,
            recipient: EffectRecipient::Target,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let mut spec = spec.clone();
    spec.effects = vec![EffectSpec::SetTapped {
        tapped: *tapped,
        recipient: EffectRecipient::AnnouncedTargets,
    }];
    let kind = match spec.kind {
        AbilityKind::Activated | AbilityKind::Spell => ProgramKind::Resolution,
        AbilityKind::Triggered => ProgramKind::TriggerResolution,
        AbilityKind::Static => return None,
    };
    target_set::lower(&spec, kind, maximum)
}

fn validate_announced_target(program: &mut Program) -> Option<()> {
    program
        .required_capabilities
        .insert(Capability::TargetValidation);
    let target = *program
        .parameters
        .iter()
        .find(|p| p.value_type == ValueType::Target)?;
    // Check the announcement before any effect changes the target. Keep the
    // live source check local to the operations that need it.
    program
        .operations
        .retain(|operation| !matches!(operation, Operation::ValidateTarget { target_spec: 1, .. }));
    program.operations.insert(
        0,
        Operation::ValidateTarget {
            target,
            target_spec: 1,
        },
    );
    Some(())
}

fn lower_leaf(spec: &AbilitySpec, announced: bool) -> Option<Program> {
    match spec.effects.as_slice() {
        [
            EffectSpec::DestroyObject {
                recipient: EffectRecipient::Target,
                ..
            }
            | EffectSpec::SetTapped {
                recipient: EffectRecipient::Target,
                ..
            },
        ] if announced => crate::compiler::lower_one_effect_spec(spec),
        [
            EffectSpec::Primitive(EffectPrimitive::ChangeObjectCounters {
                optional: false,
                counter: Some(_),
                amount: CounterChangeAmount::Fixed(amount),
                recipient: EffectRecipient::Target,
            }),
        ] if announced && *amount > 0 => crate::compiler::lower_one_effect_spec(spec),
        [
            EffectSpec::SetTapped {
                recipient: EffectRecipient::Source,
                ..
            },
        ] => lower_source_leaf(spec, announced),
        [
            EffectSpec::ChangeSourceCounters {
                amount: ResolutionNumberExpression::Constant(amount),
                maximum: None,
                ..
            },
        ] if *amount > 0 => lower_source_leaf(spec, announced),
        _ => None,
    }
}

fn lower_source_leaf(spec: &AbilitySpec, announced: bool) -> Option<Program> {
    let mut program = crate::compiler::lower_one_effect_spec(spec)?;
    if announced {
        let [target] = *program.parameters.as_slice() else {
            return None;
        };
        // A source-only program uses the invocation's implicit source. With
        // an announced target, the distinct object input binds that source.
        let index = crate::compiler::spell_cantrip::next_register_index(&program)?;
        let source = Register::new(index, ValueType::Object);
        program.parameters[0] = source;
        program.operations.insert(
            0,
            Operation::AsTarget {
                out: target,
                input: source,
            },
        );
    }
    Some(program)
}
