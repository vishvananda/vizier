use crate::{compile_json_line, default_ruleset};

pub(crate) fn bloodfire_infusion_compiles_from_oracle_text() {
    let source = serde_json::json!({
        "oracle_id": "d5bd7c0b-c412-47ed-afb8-1a9ba04be77c",
        "name": "Bloodfire Infusion",
        "layout": "normal",
        "mana_cost": "{2}{R}",
        "type_line": "Enchantment — Aura",
        "oracle_text": "Enchant creature you control\n{R}, Sacrifice enchanted creature: This Aura deals damage equal to the sacrificed creature's power to each creature.",
        "keywords": ["Enchant"]
    });
    assert_roundtrip(&source);
}

pub(crate) fn remaining_assigned_auras_compile_from_oracle_text() {
    let sources = [
        serde_json::json!({
            "oracle_id": "35e2730e-b3aa-4080-aae8-7b3ad1e59848",
            "name": "Kithkin Armor", "layout": "normal", "mana_cost": "{W}",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant creature\nEnchanted creature can't be blocked by creatures with power 3 or greater.\nSacrifice this Aura: The next time a source of your choice would deal damage to enchanted creature this turn, prevent that damage.",
            "keywords": ["Enchant"]
        }),
        serde_json::json!({
            "oracle_id": "acab4fa9-d9ab-4a89-a50f-0cee9d7ca0c3",
            "name": "Archery Training", "layout": "normal", "mana_cost": "{W}",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant creature\nAt the beginning of your upkeep, you may put an arrow counter on this Aura.\nEnchanted creature has \"{T}: This creature deals X damage to target attacking or blocking creature, where X is the number of arrow counters on Archery Training.\"",
            "keywords": ["Enchant"]
        }),
        serde_json::json!({
            "oracle_id": "0b633017-bfdf-47cd-a60f-c93816b47e9c",
            "name": "Arcane Teachings", "layout": "normal", "mana_cost": "{2}{R}",
            "type_line": "Enchantment — Aura",
            "oracle_text": "Enchant creature (Target a creature as you cast this. This card enters attached to that creature.)\nEnchanted creature gets +2/+2 and has \"{T}: This creature deals 1 damage to any target.\"",
            "keywords": ["Enchant"]
        }),
    ];
    for source in &sources {
        let card = assert_roundtrip(source);
        match source["name"].as_str() {
            Some("Archery Training") => assert_archery_training_abilities(&card),
            Some("Kithkin Armor") => assert_kithkin_armor_abilities(&card),
            Some("Arcane Teachings") => {
                assert!(card.abilities.iter().any(|ability| matches!(
                    ability.spec.effects.as_slice(),
                    [crate::EffectSpec::StaticPowerToughness {
                        power: 2,
                        toughness: 2,
                        ..
                    }]
                )));
                assert!(card.abilities.iter().any(|ability| matches!(
                    &ability.ast,
                    crate::AbilityAst::StaticGrantAbility { granted, .. }
                        if matches!(granted.as_ref(), crate::AbilityAst::ActivatedEffects { .. })
                )));
            }
            _ => {}
        }
    }
}

fn assert_archery_training_abilities(card: &crate::CompiledCard) {
    assert!(card.abilities.iter().any(|ability| matches!(
        &ability.ast,
        crate::AbilityAst::TriggeredEffects { effects, .. }
            if matches!(effects.as_slice(), [crate::EffectSpec::Primitive(
                crate::EffectPrimitive::ChangeObjectCounters {
                    optional: true,
                    counter: Some(crate::CounterKind::Arrow),
                    recipient: crate::EffectRecipient::Source,
                    ..
                }
            )])
    )));

    let activation = card
        .abilities
        .iter()
        .find_map(|ability| {
            if let crate::AbilityAst::StaticGrantAbility { granted, .. } = &ability.ast {
                Some(granted.as_ref())
            } else {
                None
            }
        })
        .expect("counter-scaled granted activation");
    assert!(matches!(
        activation,
        crate::AbilityAst::ActivatedEffects { targets, effects, .. }
            if targets[0].predicate == crate::TargetSpecPredicate::AttackingOrBlockingCreature
                && effects.as_slice() == [crate::EffectSpec::Primitive(crate::EffectPrimitive::DealDamage { kind: (), amount: crate::NumberExpr::Extension(crate::NumberQuery::GrantingObjectCounterCount(crate::CounterKind::Arrow)), recipient: crate::EffectRecipient::Target })]
    ));
}

fn assert_kithkin_armor_abilities(card: &crate::CompiledCard) {
    assert!(card.abilities.iter().any(|ability| matches!(
        ability.spec.effects.as_slice(),
        [crate::EffectSpec::StaticSelectedPermanentEffects { selector, effects }]
            if selector.attached_to_source()
                && effects == &[crate::StaticPermanentEffect::RestrictBlockersByPowerAtLeast {
                    minimum_power: 3,
                }]
    )));
    assert!(card.abilities.iter().any(|ability| matches!(
        &ability.ast,
        crate::AbilityAst::ActivatedEffects { activation, effects, .. }
            if activation.source_disposition == crate::ActivationSourceDisposition::Sacrifice
                && matches!(effects.as_slice(), [crate::EffectSpec::Primitive(
                    crate::EffectPrimitive::PreventDamage {
                        subject: crate::DamagePreventionSubject::Recipient(
                            crate::EffectRecipient::AttachedObject
                        ),
                        source: crate::DamageSourceSpec::Chosen { color: None },
                        ..
                    }
                )])
    )));
}

fn assert_roundtrip(row: &serde_json::Value) -> crate::CompiledCard {
    let ruleset = default_ruleset().expect("ruleset");
    let source = row.to_string();
    let compiled = compile_json_line(&source, &ruleset).expect("Oracle compilation");
    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
    let encoded = crate::compile_cardpack_artifact(&source, &evidence).expect("artifact");
    let pack = crate::load_cardpack(&encoded).expect("decode");
    assert_eq!(crate::encode_cardpack(&pack).expect("encode"), encoded);
    let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    let text = report.plain_text(&pack.catalog).expect("rendered text");
    assert_eq!(
        crate::normalize_oracle_for_comparison(&text, &compiled.card.keywords).unwrap(),
        crate::normalize_oracle_for_comparison(
            row["oracle_text"].as_str().expect("Oracle text"),
            &compiled.card.keywords,
        )
        .unwrap()
    );
    compiled
}

pub(crate) fn assert_aura_contracts() {
    crate::compiler_corpus_cap_aura_tests::assert_contracts();
    bloodfire_infusion_compiles_from_oracle_text();
    remaining_assigned_auras_compile_from_oracle_text();
    attached_activation_costs_bind_the_printed_permanents();
}

fn attached_activation_costs_bind_the_printed_permanents() {
    use crate::{
        AdditionalCostExtension, AdditionalCostSpec, TargetSpecControllerRelation,
        TargetSpecPredicate,
    };

    let ruleset = default_ruleset().expect("ruleset");
    let betrothed = include_str!("../../../fixtures/cards/sets/WTH/candidates.jsonl")
        .lines()
        .find(|line| line.contains("77849657-c872-4d54-9149-a08bbe90f787"))
        .expect("Betrothed of Fire fixture");
    let compiled = compile_json_line(betrothed, &ruleset).expect("Betrothed of Fire");
    for cost in [
        AdditionalCostSpec::Sacrifice(TargetSpecPredicate::UntappedCreatureControlledBy(
            TargetSpecControllerRelation::SourceController,
        )),
        AdditionalCostSpec::Extension(AdditionalCostExtension::SacrificeAttachedCreature),
    ] {
        assert!(compiled.abilities.iter().any(|ability| {
            ability.spec.additional_costs.as_slice() == std::slice::from_ref(&cost)
        }));
    }

    let veterans_voice = include_str!("../../../fixtures/cards/sets/ALL/candidates.jsonl")
        .lines()
        .find(|line| line.contains("68d25ba4-d710-4090-bceb-5cfbd6bb63a1"))
        .expect("Veteran's Voice fixture");
    let compiled = compile_json_line(veterans_voice, &ruleset).expect("Veteran's Voice");
    assert!(compiled.abilities.iter().any(|ability| {
        ability.spec.additional_costs
            == [AdditionalCostSpec::Extension(
                AdditionalCostExtension::TapAttachedPermanent,
            )]
    }));
}
