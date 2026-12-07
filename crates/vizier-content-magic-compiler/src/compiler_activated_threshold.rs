use crate::{AbilityAst, EffectCondition, EffectDuration, EffectSpec};

pub(crate) fn append_delayed_source_sacrifice(
    mut ast: AbilityAst,
    threshold: u32,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let AbilityAst::ActivatedEffects {
        activation,
        effects,
        duration,
        ..
    } = &mut ast
    else {
        return None;
    };
    *duration = Some(EffectDuration::UntilEndOfTurn);
    activation.tracking = crate::ActivationTracking::ThisAbilityThisTurn;
    effects.push(EffectSpec::Conditional {
        condition: EffectCondition::AbilityActivationsThisTurnAtLeast(threshold),
        effect: Box::new(EffectSpec::ScheduleEffect {
            boundary: vizier_rules::ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End),
            unless_paid: None,
            effect: crate::ScheduledPayload::CapturedObject {
                subject: crate::EffectRecipient::Source,
                action: crate::ScheduledObjectAction::SacrificeByAbilityController,
            },
        }),
        otherwise: None,
    });
    Some((ast, "activated.ordered_effects", "effects.ordered"))
}
