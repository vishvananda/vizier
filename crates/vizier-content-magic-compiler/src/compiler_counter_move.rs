//! Lower the shared counter-transfer primitive to its canonical typed action.
use crate::{AbilitySpec, EffectPrimitive, EffectSpec};
use vizier_rules::Program;

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if spec.kind == crate::AbilityKind::Activated
        && spec.effects == [EffectSpec::MoveChosenCounterBetweenTargets]
    {
        return Some(vizier_content_magic::move_chosen_counter_program());
    }
    if spec.kind == crate::AbilityKind::Triggered
        && spec.effects == [EffectSpec::DuplicateDepartedCounters]
        && let [target] = spec.targets.as_slice()
        && target.maximum == 1
        && target.minimum <= 1
    {
        return Some(if target.minimum == 0 {
            vizier_content_magic::duplicate_departed_counters_target_group_program()
        } else {
            vizier_content_magic::duplicate_departed_counters_program()
        });
    }
    if spec.kind == crate::AbilityKind::Triggered
        && spec.effects == [EffectSpec::AdjustExistingCounters]
        && spec.targets.as_slice()
            == [crate::ability_spec::one(
                crate::TargetSpecPredicate::Permanent,
            )]
    {
        return Some(vizier_content_magic::counter_adjustment::program());
    }
    if let [EffectSpec::DistributeCountersAtResolution { counter, amount }] =
        spec.effects.as_slice()
    {
        return (spec.kind == crate::AbilityKind::Triggered && spec.targets.is_empty())
            .then(|| vizier_content_magic::counter_distribution::program(*counter, *amount));
    }
    let [
        EffectSpec::Primitive(EffectPrimitive::TransferCounters {
            donor: crate::EffectRecipient::Source,
            recipient: crate::EffectRecipient::ResolutionObject { index: 0 },
            counter,
            count,
            ..
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != crate::AbilityKind::Triggered || !spec.targets.is_empty() {
        return None;
    }
    Some(vizier_content_magic::counter_move_program(*counter, *count))
}

#[cfg(test)]
pub(crate) fn assert_subject_bindings() {
    use crate::EffectRecipient;
    let (ast, _, _) = crate::compiler_graft::graft(2).remove(1);
    let original = AbilitySpec::from_ast(&ast);
    assert!(lower(&original).is_some());
    for (donor, recipient) in [
        (
            EffectRecipient::Target,
            EffectRecipient::ResolutionObject { index: 0 },
        ),
        (
            EffectRecipient::Source,
            EffectRecipient::ResolutionObject { index: 1 },
        ),
        (
            EffectRecipient::ResolutionObject { index: 0 },
            EffectRecipient::Source,
        ),
    ] {
        let mut spec = original.clone();
        let EffectSpec::Primitive(EffectPrimitive::TransferCounters {
            donor: from,
            recipient: to,
            ..
        }) = &mut spec.effects[0]
        else {
            panic!("typed transfer");
        };
        *from = donor;
        *to = recipient;
        assert!(
            lower(&spec).is_none(),
            "unsupported binding must not silently use the source/observed pair"
        );
    }
}
