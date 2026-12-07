//! Compose mana production with the existing source untap restriction.
use vizier_rules::{
    ActionKind, Capability, DurationKind, DurationPlayer, DurationStep, Operation, Program,
    Register, ValueType,
};

use crate::{
    AbilityAst, AbilitySpec, EffectPrimitive, EffectRecipient, EffectSpec, ReplacementEffectSpec,
};

pub(crate) fn with_next_untap(
    mut ast: AbilityAst,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let AbilityAst::ActivatedEffects {
        activation,
        effects,
        ..
    } = &mut ast
    else {
        return None;
    };
    if !activation.mana_ability
        || !matches!(
            effects.as_slice(),
            [EffectSpec::Primitive(
                EffectPrimitive::ProduceResources { .. }
            )]
        )
    {
        return None;
    }
    effects.push(EffectSpec::ReplacementEffect(
        ReplacementEffectSpec::UntapDuringControllersUntapStep {
            recipient: EffectRecipient::Source,
        },
    ));
    lower(&AbilitySpec::from_ast(&ast))?;
    Some((ast, "activated.mana_and_next_untap", "mana.and_next_untap"))
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [
        mana @ EffectSpec::Primitive(EffectPrimitive::ProduceResources {
            choices,
            stored_kind: None,
            dynamic_count: None,
            validation: false,
            ..
        }),
        EffectSpec::ReplacementEffect(ReplacementEffectSpec::UntapDuringControllersUntapStep {
            recipient: EffectRecipient::Source,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if !spec.activation.as_ref()?.mana_ability
        || !spec.targets.is_empty()
        || spec.duration.is_some()
        || choices.len() < 2
        || choices.iter().any(|choice| choice.len() != 1)
    {
        return None;
    }
    let mut program = crate::compiler_effects::lower_mana(mana, true)?;
    program.kind = vizier_rules::ProgramKind::Resolution;
    if program.operations.pop() != Some(Operation::Return) {
        return None;
    }
    // The ordinary choice program owns registers 0 through 3.
    let source = Register::new(4, ValueType::Target);
    let duration = Register::new(5, ValueType::Duration);
    program.parameters.push(source);
    program.operations.extend([
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilNextStep {
                player: DurationPlayer::EffectController,
                step: DurationStep::Upkeep,
            },
        },
        Operation::ApplyAction {
            kind: ActionKind::RestrictObjectUntap,
            inputs: vec![source, duration],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    program
        .required_capabilities
        .insert(Capability::CoreAction(ActionKind::RestrictObjectUntap));
    Some(program)
}

#[cfg(test)]
#[path = "compiler_mana_next_untap_tests.rs"]
pub(crate) mod tests;
