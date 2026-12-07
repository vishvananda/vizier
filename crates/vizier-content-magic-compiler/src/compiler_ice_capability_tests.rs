use crate::{
    ActivationConditionValue, ActivationTiming, ActivationTracking, AdditionalCostSpec,
    EffectDuration, EffectSpec, NumberExpr, PermanentType, TargetSpecControllerRelation,
    TargetSpecPredicate, compile_json_line, default_ruleset,
};

fn source(name: &str, oracle_text: &str, mana_cost: &str, type_line: &str) -> String {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000c001",
        "name": name,
        "layout": "normal",
        "mana_cost": mana_cost,
        "type_line": type_line,
        "oracle_text": oracle_text,
        "power": if type_line.starts_with("Artifact") { serde_json::Value::Null } else { serde_json::json!("1") },
        "toughness": if type_line.starts_with("Artifact") { serde_json::Value::Null } else { serde_json::json!("1") },
    })
    .to_string()
}

fn assert_rendered(card: crate::CompiledCard, expected: &str) {
    let ruleset = default_ruleset().expect("ruleset");
    let linked =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&catalog).expect("rules text"), expected);
}

pub(super) fn kjeldoran_guard_compiles_snow_combat_delayed_sacrifice() {
    let card = compile_json_line(
        &source(
            "Kjeldoran Guard",
            "{T}: Target creature gets +1/+1 until end of turn. When that creature leaves the battlefield this turn, sacrifice this creature. Activate only during combat and only if defending player controls no snow lands.",
            "{1}{W}",
            "Creature — Human Soldier",
        ),
        &default_ruleset().expect("ruleset"),
    )
    .expect("Kjeldoran Guard");
    let ability = &card.abilities[0].spec;
    assert_eq!(
        ability.activation.as_ref().unwrap().timing,
        ActivationTiming::Combat
    );
    assert_eq!(
        ability.activation.as_ref().unwrap().conditions,
        [crate::ActivationCondition {
            value: ActivationConditionValue::DefendingPlayerControlsSnowLand,
            comparison: vizier_rules::IntegerComparison::Equal,
            operand: 0,
        }]
    );
    assert!(matches!(
        ability.targets.as_slice(),
        [crate::TargetSpec {
            predicate: TargetSpecPredicate::PermanentTypes(types),
            ..
        }] if types == &[PermanentType::Creature]
    ));
    assert!(matches!(
        ability.effects.as_slice(),
        [
            EffectSpec::Pump {
                power: NumberExpr::Constant(1),
                toughness: NumberExpr::Constant(1),
                recipient: crate::EffectRecipient::Target,
            },
            EffectSpec::CreateDelayedZoneChangeTrigger {
                subject: crate::EffectRecipient::Target,
                effect,
                ..
            }
        ]
            if matches!(effect.as_ref(), EffectSpec::SacrificeBoundObject)
    ));
    assert_eq!(ability.duration, Some(EffectDuration::UntilEndOfTurn));
    assert_rendered(
        card,
        "{T}: Target creature gets +1/+1 until end of turn. When that creature leaves the battlefield this turn, sacrifice this creature. Activate only during combat and only if defending player controls no snow lands.",
    );
}

pub(super) fn goblin_ski_patrol_compiles_old_once_snow_mountain_wording() {
    let card = compile_json_line(
        &source(
            "Goblin Ski Patrol",
            "{1}{R}: This creature gets +2/+0 and gains flying. Its controller sacrifices it at the beginning of the next end step. Activate only once and only if you control a snow Mountain.",
            "{1}{R}",
            "Creature — Goblin",
        ),
        &default_ruleset().expect("ruleset"),
    )
    .expect("Goblin Ski Patrol");
    let ability = &card.abilities[0].spec;
    assert_eq!(
        ability.activation.as_ref().unwrap().tracking,
        ActivationTracking::OncePerObject
    );
    assert_eq!(
        ability.activation.as_ref().unwrap().conditions[0].value,
        ActivationConditionValue::ActivatorControlsSnowMountain
    );
    assert_eq!(ability.duration, Some(EffectDuration::Permanent));
    assert!(matches!(
        ability.effects.as_slice(),
        [
            EffectSpec::Pump {
                power: NumberExpr::Constant(2),
                toughness: NumberExpr::Constant(0),
                recipient: crate::EffectRecipient::Source
            },
            EffectSpec::GrantKeyword {
                keyword: crate::GrantedKeyword::Flying,
                recipient: crate::EffectRecipient::Source,
            },
            EffectSpec::ScheduleEffect {
                effect: crate::ScheduledPayload::CapturedObject {
                    subject: crate::EffectRecipient::Source,
                    action: crate::ScheduledObjectAction::SacrificeByObjectController,
                },
                ..
            }
        ]
    ));
    assert_rendered(
        card,
        "{1}{R}: This creature gets +2/+0 and gains flying. Its controller sacrifices it at the beginning of the next end step. Activate only once and only if you control a snow Mountain.",
    );
}

pub(super) fn karplusan_giant_compiles_snow_land_tap_cost() {
    let card = compile_json_line(
        &source(
            "Karplusan Giant",
            "Tap an untapped snow land you control: This creature gets +1/+1 until end of turn.",
            "{6}{R}",
            "Creature — Giant",
        ),
        &default_ruleset().expect("ruleset"),
    )
    .expect("Karplusan Giant");
    let ability = &card.abilities[0].spec;
    assert!(matches!(
        ability.additional_costs.as_slice(),
        [AdditionalCostSpec::Exhaust(
            TargetSpecPredicate::PermanentCharacteristics {
                required_types,
                required_supertypes,
                controller: TargetSpecControllerRelation::SourceController,
                ..
            }
        )] if required_types == &[PermanentType::Land]
            && required_supertypes == &["Snow"]
    ));
    assert!(matches!(
        ability.effects.as_slice(),
        [EffectSpec::Pump {
            power: NumberExpr::Constant(1),
            toughness: NumberExpr::Constant(1),
            recipient: crate::EffectRecipient::Source,
        }]
    ));
    assert_eq!(ability.duration, Some(EffectDuration::UntilEndOfTurn));
    assert_rendered(
        card,
        "Tap an untapped snow land you control: This creature gets +1/+1 until end of turn.",
    );
}

pub(super) fn arcums_sleigh_compiles_defending_snow_land_condition() {
    let card = compile_json_line(
        &source(
            "Arcum's Sleigh",
            "{2}, {T}: Target creature gains vigilance until end of turn. Activate only during combat and only if defending player controls a snow land.",
            "{1}",
            "Artifact",
        ),
        &default_ruleset().expect("ruleset"),
    )
    .expect("Arcum's Sleigh");
    let ability = &card.abilities[0].spec;
    assert_eq!(
        ability.activation.as_ref().unwrap().timing,
        ActivationTiming::Combat
    );
    assert_eq!(
        ability.activation.as_ref().unwrap().conditions[0].value,
        ActivationConditionValue::DefendingPlayerControlsSnowLand
    );
    assert!(matches!(
        ability.effects.as_slice(),
        [EffectSpec::GrantKeyword {
            keyword: crate::GrantedKeyword::Vigilance,
            recipient: crate::EffectRecipient::Target
        }]
    ));
    assert_eq!(ability.duration, Some(EffectDuration::UntilEndOfTurn));
    assert_rendered(
        card,
        "{2}, {T}: Target creature gains vigilance until end of turn. Activate only during combat and only if defending player controls a snow land.",
    );
}

pub(super) fn all_assertions() {
    kjeldoran_guard_compiles_snow_combat_delayed_sacrifice();
    goblin_ski_patrol_compiles_old_once_snow_mountain_wording();
    karplusan_giant_compiles_snow_land_tap_cost();
    arcums_sleigh_compiles_defending_snow_land_condition();
}
