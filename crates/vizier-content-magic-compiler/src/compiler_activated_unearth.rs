use crate::{
    AbilityAst, AbilityZone, ActivationTiming, EffectRecipient, EffectSpec, GrantedKeyword,
    ZoneMoveDestination, ZoneMovePlacement,
};
use vizier_rules::{RegionKind, ScheduleBoundaryKind, ScheduleStep};

/// Unearth is an activated graveyard ability. The result must be bound to the
/// returned incarnation before its haste, delayed exile, and departure
/// replacement are installed; the lowering of that binding is separate.
pub(crate) fn unearth(
    mut activation: crate::ActivationSpec,
) -> (AbilityAst, &'static str, &'static str) {
    activation.active_zones = Some(vec![AbilityZone::Graveyard]);
    activation.timing = ActivationTiming::Sorcery;
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: Vec::new(),
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![
                EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(crate::SourceMovement {
                    object: vizier_content_text::effect::SourceMovementObject::Source,
                    optional: false,
                    followup: None,
                    destination: ZoneMoveDestination::SourceControllerBattlefield,
                })),
                EffectSpec::GrantKeyword {
                    keyword: GrantedKeyword::Haste,
                    recipient: EffectRecipient::Source,
                },
                EffectSpec::ScheduleEffect {
                    boundary: ScheduleBoundaryKind::any(ScheduleStep::End),
                    unless_paid: None,
                    effect: crate::ScheduledPayload::CapturedObject {
                        subject: crate::EffectRecipient::Source,
                        action: crate::ScheduledObjectAction::Move(
                            ZoneMoveDestination::SharedRegion {
                                region: RegionKind::Exile,
                                placement: ZoneMovePlacement::Top,
                            },
                        ),
                    },
                },
            ],
            duration: None,
        },
        "keyword.unearth_mana",
        "card_flow.unearth",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        ReminderPolicy, RulesTextRenderer, build_catalog, compile_json_line, default_ruleset,
        ruleset_for_cards,
    };

    pub(crate) fn unearth_oracle_compiles_and_renders() {
        let base = default_ruleset().expect("ruleset");
        for cost in ["{B}", "{2}", "{1}{U}{B}", "{0}"] {
            let reminder = format!(
                "Unearth {cost} ({cost}: Return this card from your graveyard to the battlefield. It gains haste. Exile it at the beginning of the next end step or if it would leave the battlefield. Unearth only as a sorcery.)"
            );
            let source = format!(
                r#"{{"oracle_id":"00000000-0000-4000-8000-00000000e084","name":"Generic Unearther","layout":"normal","mana_cost":"{{3}}","type_line":"Creature — Beast","oracle_text":"{reminder}","power":"2","toughness":"2","keywords":["Unearth"]}}"#
            );
            let compiled = compile_json_line(&source, &base).expect("unearth Oracle text");
            let spec = &compiled.abilities[0].spec;
            assert_eq!(spec.active_zones, [AbilityZone::Graveyard]);
            assert_eq!(
                spec.activation.as_ref().expect("unearth activation").timing,
                ActivationTiming::Sorcery
            );
            assert!(matches!(
                spec.effects.first(),
                Some(EffectSpec::Primitive(crate::EffectPrimitive::MoveSource(
                    crate::SourceMovement {
                        object: vizier_content_text::effect::SourceMovementObject::Source,
                        optional: false,
                        followup: None,
                        destination: ZoneMoveDestination::SourceControllerBattlefield,
                    }
                )))
            ));
            let ruleset =
                ruleset_for_cards(&base, std::slice::from_ref(&compiled)).expect("card ruleset");
            let catalog = build_catalog(vec![compiled], &ruleset).expect("catalog");
            let plain = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(plain.is_complete(), "{:?}", plain.errors);
            assert_eq!(
                plain.plain_text(&catalog).unwrap(),
                format!("Unearth {cost}")
            );
            let expanded = RulesTextRenderer::new(&catalog, ReminderPolicy::Standard)
                .render_card(catalog.cards[0].id);
            assert!(expanded.is_complete(), "{:?}", expanded.errors);
            assert_eq!(expanded.plain_text(&catalog).unwrap(), reminder);
        }
    }
}
