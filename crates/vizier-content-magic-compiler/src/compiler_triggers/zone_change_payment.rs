use crate::{
    AbilityAst, AbilityZone, EffectSpec, PermanentType, ResolutionPaymentCostSpec,
    ResolutionPaymentSpec, TriggerControllerScope, TriggerPlayer, TriggerSubject,
    ZoneChangeReasonFilter,
};

use super::{ZoneChangeTriggerParts, zone_change_effect_trigger_ast};

pub(crate) fn death_payment(
    kind: PermanentType,
    controller_scope: TriggerControllerScope,
    zone_change_reason: ZoneChangeReasonFilter,
    cost: crate::ManaCostExpr,
    effect: EffectSpec,
) -> AbilityAst {
    zone_change_effect_trigger_ast(
        ZoneChangeTriggerParts {
            from_zone: Some(AbilityZone::Battlefield),
            to_zone: Some(AbilityZone::Graveyard),
            zone_change_reason,
            permanent_types: vec![kind],
            controller_scope,
            exclude_source: false,
            subject: TriggerSubject::Any,
        },
        Some(ResolutionPaymentSpec {
            cost: ResolutionPaymentCostSpec::Fixed(cost),
            payer: TriggerPlayer::AbilityController,
            effect_on: crate::ResolutionPaymentOutcome::Paid,
            repetition: crate::ResolutionPaymentRepetition::Once,
            preparation_effects: Vec::new(),
            alternate_effects: Vec::new(),
        }),
        effect,
    )
}
