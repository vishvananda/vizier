//! Adjacent Support and temporary control instructions resolve as one spell.

use crate::{
    AbilityAst, AbilityKind, AbilitySpec, CounterChangeAmount, CounterKind, EffectDuration,
    EffectRecipient, EffectSpec, GrantedKeyword, PermanentType, SpellEffectSpec,
    TargetSpecPredicate,
};
use vizier_rules::Program;

pub(super) fn support_and_control(
    support: AbilityAst,
    control: AbilityAst,
) -> Option<SpellEffectSpec> {
    let (AbilityAst::SpellEffects(mut support), AbilityAst::SpellEffects(control)) =
        (support, control)
    else {
        return None;
    };
    if !is_support_two(&support) || !is_temporary_control_untap_haste(&control) {
        return None;
    }

    support.targets.extend(control.targets);
    support.effects.extend(control.effects);
    support.duration = control.duration;
    Some(support)
}

fn is_support_two(spell: &SpellEffectSpec) -> bool {
    spell.duration.is_none()
        && matches!(
            spell.targets.as_slice(),
            [target]
                if target.minimum == 0
                    && target.maximum == 2
                    && matches!(
                        &target.predicate,
                        TargetSpecPredicate::PermanentTypes(types)
                            if types.as_slice() == [PermanentType::Creature]
                    )
        )
        && matches!(
            spell.effects.as_slice(),
            [EffectSpec::Primitive(
                crate::EffectPrimitive::ChangeObjectCounters {
                    optional: false,
                    counter: Some(CounterKind::PlusOnePlusOne),
                    amount: CounterChangeAmount::Fixed(1),
                    recipient: EffectRecipient::AnnouncedTargets,
                }
            )]
        )
}

fn is_temporary_control_untap_haste(spell: &SpellEffectSpec) -> bool {
    spell.duration == Some(EffectDuration::UntilEndOfTurn)
        && matches!(
            spell.targets.as_slice(),
            [target]
                if target.minimum == 1
                    && target.maximum == 1
                    && matches!(
                        &target.predicate,
                        TargetSpecPredicate::PermanentTypes(types)
                            if types.as_slice() == [PermanentType::Creature]
                    )
        )
        && matches!(
            spell.effects.as_slice(),
            [
                EffectSpec::SetController {
                    recipient: EffectRecipient::Target,
                    controller: crate::EffectPlayer::AbilityController,
                },
                EffectSpec::SetTapped {
                    tapped: false,
                    recipient: EffectRecipient::Target,
                },
                EffectSpec::GrantKeyword {
                    keyword: GrantedKeyword::Haste,
                    recipient: EffectRecipient::Target,
                },
            ]
        )
}

fn support_temporary_control_spec(spec: &AbilitySpec) -> bool {
    if spec.kind != AbilityKind::Spell
        || spec.targets.len() != 2
        || spec.duration != Some(EffectDuration::UntilEndOfTurn)
        || spec.mode_choice.is_some()
        || spec.resolution_payment.is_some()
        || spec.resolution_sacrifice.is_some()
        || spec.resolution_object_choice.is_some()
        || !spec.resolution_objects.is_empty()
        || !spec.resolution_mana_spend_restrictions.is_empty()
    {
        return false;
    }
    let creature_target = |target: &crate::TargetSpec, minimum, maximum| {
        target.minimum == minimum
            && target.maximum == maximum
            && target.distinct
            && target.chooser == crate::TargetChooser::AbilityController
            && target.predicate
                == TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature])
    };
    if !creature_target(&spec.targets[0], 0, 2) || !creature_target(&spec.targets[1], 1, 1) {
        return false;
    }
    matches!(
        spec.effects.as_slice(),
        [
            EffectSpec::Primitive(crate::EffectPrimitive::ChangeObjectCounters {
                optional: false,
                counter: Some(CounterKind::PlusOnePlusOne),
                amount: CounterChangeAmount::Fixed(1),
                recipient: EffectRecipient::AnnouncedTargets,
            }),
            EffectSpec::SetController {
                recipient: EffectRecipient::Target,
                controller: crate::EffectPlayer::AbilityController,
            },
            EffectSpec::SetTapped {
                tapped: false,
                recipient: EffectRecipient::Target,
            },
            EffectSpec::GrantKeyword {
                keyword: GrantedKeyword::Haste,
                recipient: EffectRecipient::Target,
            },
        ]
    )
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    support_temporary_control_spec(spec)
        .then(vizier_content_magic::support_temporary_control_program::program)
}

pub(super) fn contributions(spec: &AbilitySpec) -> Option<Vec<Program>> {
    if !support_temporary_control_spec(spec) {
        return None;
    }
    let mut control_spec = spec.clone();
    control_spec.targets = vec![spec.targets.get(1)?.clone()];
    control_spec.effects = spec.effects[1..].to_vec();
    crate::compiler_temporary_control::contributions(&control_spec)
}

#[cfg(test)]
#[path = "compiler_support_temporary_control_tests.rs"]
pub(crate) mod tests;
