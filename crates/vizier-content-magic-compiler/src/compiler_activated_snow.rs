use crate::{
    AbilityAst, ActivationSpec, AdditionalCostSpec, EffectDuration, EffectRecipient, EffectSpec,
    GrantedKeyword,
};

pub(super) fn source_pump_keyword_then_sacrifice(
    activation: ActivationSpec,
    additional_costs: Vec<AdditionalCostSpec>,
    power: i64,
    toughness: i64,
    keyword: GrantedKeyword,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![
                EffectSpec::Pump {
                    power: crate::NumberExpr::Constant(power),
                    toughness: crate::NumberExpr::Constant(toughness),
                    recipient: EffectRecipient::Source,
                },
                EffectSpec::GrantKeyword {
                    keyword,
                    recipient: EffectRecipient::Source,
                },
                EffectSpec::ScheduleEffect {
                    boundary: vizier_rules::ScheduleBoundaryKind::any(
                        vizier_rules::ScheduleStep::End,
                    ),
                    unless_paid: None,
                    effect: crate::ScheduledPayload::CapturedObject {
                        subject: crate::EffectRecipient::Source,
                        action: crate::ScheduledObjectAction::SacrificeByObjectController,
                    },
                },
            ],
            duration: Some(EffectDuration::Permanent),
        },
        "activated.source_grant_keyword_and_sacrifice_next_end_step",
        "continuous.grant_keyword_and_delayed_sacrifice",
    )
}
