//! Temporary targeted control, untapping and haste, using the shared effects.

use crate::{
    AbilityAst, AbilitySpec, EffectDuration, EffectPlayer, EffectRecipient, EffectSpec,
    GrantedKeyword, PermanentType, TargetSpecPredicate,
};
use vizier_rules::{ActionKind, Capability, Operation, Program, Register, ValueType};

pub(super) fn untap_haste_spell(tail: Vec<EffectSpec>) -> (AbilityAst, &'static str, &'static str) {
    let mut effects = vec![
        EffectSpec::SetController {
            recipient: EffectRecipient::Target,
            controller: EffectPlayer::AbilityController,
        },
        EffectSpec::SetTapped {
            tapped: false,
            recipient: EffectRecipient::Target,
        },
        EffectSpec::GrantKeyword {
            keyword: GrantedKeyword::Haste,
            recipient: EffectRecipient::Target,
        },
    ];
    effects.extend(tail);
    (
        crate::ability_spec::spell_effects(
            vec![crate::ability_spec::one(
                TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature]),
            )],
            effects,
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "spell.temporary_control_untap_haste",
        "continuous.temporary_control_untap_haste",
    )
}

fn parts(spec: &AbilitySpec) -> Option<(AbilitySpec, &[EffectSpec])> {
    let [
        control @ EffectSpec::SetController {
            recipient: EffectRecipient::Target,
            controller: EffectPlayer::AbilityController,
        },
        EffectSpec::SetTapped {
            tapped: false,
            recipient: EffectRecipient::Target,
        },
        EffectSpec::GrantKeyword {
            keyword: GrantedKeyword::Haste,
            recipient: EffectRecipient::Target,
        },
        tail @ ..,
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.duration != Some(EffectDuration::UntilEndOfTurn)
        || !(tail.is_empty() || matches!(tail, [EffectSpec::ReorderRegionTop { .. }]))
    {
        return None;
    }
    let mut controller = spec.clone();
    controller.effects = vec![control.clone()];
    Some((controller, tail))
}

pub(super) fn contributions(spec: &AbilitySpec) -> Option<Vec<Program>> {
    if let Some(programs) = crate::compiler_support_temporary_control::contributions(spec) {
        return Some(programs);
    }
    let (controller, _) = parts(spec)?;
    let mut programs = crate::compiler_continuous_effect::contributions(&controller);
    programs.push(
        crate::compiler_continuous_effect::constant_keyword_contribution_for_capture(
            GrantedKeyword::Haste,
            crate::compiler_continuous_captures::target_effect_captures()[0],
        ),
    );
    Some(programs)
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let (controller, tail) = parts(spec)?;
    let mut program = crate::compiler_continuous_effect::controller_resolution(&controller)?;
    let target = program.parameters[0];
    let player = program.parameters[2];
    // controller_resolution owns registers 0 through 4 and the control captures.
    let untapped = Register::new(5, ValueType::Bool);
    program
        .required_capabilities
        .insert(Capability::CoreAction(ActionKind::SetObjectTapped));
    program.operations.pop();
    program.operations.extend([
        Operation::ConstBool {
            out: untapped,
            value: false,
        },
        Operation::ApplyAction {
            kind: ActionKind::SetObjectTapped,
            inputs: vec![target, untapped],
            continuation_slot: None,
            item_bound: 1,
        },
    ]);
    if !tail.is_empty() {
        let [effect] = tail else {
            return None;
        };
        let count = crate::compiler_ordered_zones::scry_count(effect)?;
        crate::compiler_ordered_zones::append_scry(
            &mut program,
            player,
            [
                Register::new(6, ValueType::Region),
                Register::new(7, ValueType::Int),
            ],
            count,
            1,
        );
    }
    program.operations.push(Operation::Return);
    Some(program)
}

#[cfg(test)]
#[path = "compiler_temporary_control_tests.rs"]
pub(crate) mod tests;
