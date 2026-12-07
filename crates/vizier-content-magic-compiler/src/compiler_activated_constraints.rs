use super::{AbilityAst, EffectDuration, EffectSpec, TargetSpecPredicate, activated_effects};

pub(crate) fn low_power_unblockable(
    activation: crate::ActivationSpec,
    maximum_power: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        activated_effects(
            activation,
            vec![crate::ability_spec::one(
                TargetSpecPredicate::CreaturePowerAtMost(maximum_power),
            )],
            vec![EffectSpec::CantBeBlockedUntilEndOfTurn {
                recipient: crate::EffectRecipient::Target,
            }],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "activated.target_cant_be_blocked_eot",
        "combat.cant_be_blocked_until_end_of_turn",
    )
}

pub(crate) fn damage_protection_and_exile(
    activation: crate::ActivationSpec,
    target: TargetSpecPredicate,
) -> (AbilityAst, &'static str, &'static str) {
    (
        activated_effects(
            activation,
            vec![crate::ability_spec::one(target)],
            vec![
                EffectSpec::CantBeRegeneratedUntilEndOfTurn,
                EffectSpec::CreateRuleEffect {
                    rule: vizier_rules::CapturedRuleKind::CantPreventOrRedirectDamageToObject,
                    recipient: super::EffectRecipient::Target,
                    duration: EffectDuration::UntilEndOfTurn,
                },
                EffectSpec::CreateDelayedZoneChangeTrigger {
                    event: crate::DelayedObjectEvent::ZoneChange {
                        from_zone: crate::AbilityZone::Battlefield,
                        to_zone: crate::AbilityZone::Graveyard,
                    },
                    subject: super::EffectRecipient::Target,
                    effect: Box::new(EffectSpec::Primitive(crate::EffectPrimitive::MoveTarget(
                        crate::ZoneMoveDestination::SharedRegion {
                            region: vizier_rules::RegionKind::Exile,
                            placement: crate::ZoneMovePlacement::Top,
                        }
                        .into(),
                    ))),
                },
            ],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "activated.target_damage_protection_and_exile",
        "damage.target_protection_and_exile",
    )
}
