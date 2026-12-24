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
    assert_roundtrip(&sources[0]);
    let compiled = assert_roundtrip(&sources[1]);
    assert_archery_training_abilities(&compiled);
    assert_roundtrip(&sources[2]);
}

fn assert_archery_training_abilities(card: &crate::CompiledCard) {
    let ability = card
        .abilities
        .iter()
        .find(|ability| {
            vizier_content_magic::granting_object_counter::parameter(&ability.program).is_some()
        })
        .expect("granted counter-scaled damage program");
    assert!(!ability.intrinsic);
    assert_eq!(
        ability.spec.targets[0].predicate,
        crate::oracle_node::bindings_tests::attacking_or_blocking_creature()
    );
    assert!(
        ability
            .program
            .operations
            .iter()
            .any(|operation| matches!(operation,
        vizier_rules::Operation::ConstInt { value, .. }
            if *value == crate::CounterKind::Arrow.runtime_tag()))
    );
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
