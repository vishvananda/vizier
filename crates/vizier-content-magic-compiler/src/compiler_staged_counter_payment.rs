//! Triggered payments whose preparation effects commit before a dynamic cost
//! is locked.

use vizier_rules::ProposalKind;

use crate::{AbilityAst, EffectSpec, TriggerSpec};

pub(crate) fn staged_payment(
    mut trigger: TriggerSpec,
    cost: crate::ManaCostExpr,
    counter: crate::CounterKind,
) -> (AbilityAst, &'static str, &'static str) {
    trigger.resolution_payment = Some(crate::ResolutionPaymentSpec {
        cost: crate::ResolutionPaymentCostSpec::PerSourceCounter { cost, counter },
        payer: crate::TriggerPlayer::AbilityController,
        effect_on: crate::ResolutionPaymentOutcome::Paid,
        repetition: crate::ResolutionPaymentRepetition::Once,
        preparation_effects: vec![EffectSpec::ChangeSourceCounters {
            counter,
            amount: crate::ResolutionNumberExpression::Constant(1),
            maximum: None,
        }],
        alternate_effects: vec![EffectSpec::MoveSourceToOwnerGraveyardAsSacrifice],
    });
    (
        AbilityAst::TriggeredEffects {
            trigger: Box::new(trigger),
            active_zones: vec![crate::AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::SetChangeBySourceCounters {
                counter,
                proposal: ProposalKind::Damage,
                permanent_types: vec![crate::PermanentType::Creature],
                players: true,
            }],
            duration: None,
        },
        "trigger.step_prepare_pay_per_source_counter",
        "trigger.resolution_staged_counter_payment",
    )
}
