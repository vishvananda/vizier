use super::{
    AbilityKind, AbilityTrait, AbilityZone, ColorSet, ColorSetError, DefinitionCatalog, NumberExpr,
};
use crate::{compile_oracle_fixture, default_ruleset, ruleset_for_cards};
use std::collections::BTreeSet;
use vizier_rules::{CONTINUATION_VERSION, IR_VERSION, Program, ProgramKind};

const VERTICAL_SLICE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/vertical-slice.jsonl"
));

#[test]
fn unlimited_playtest_catalog_has_valid_ability_shapes() {
    let pack = crate::load_cardpack(include_bytes!(
        "../../../fixtures/cardpacks/unlimited-playtest.vzc"
    ))
    .expect("published Unlimited pack");
    crate::catalog_ability_shapes(&pack.catalog).expect("valid Unlimited ability shapes");
}

#[test]
fn color_set_rejects_reserved_bits_by_variant() {
    assert_eq!(
        ColorSet::from_bits(0b1000_0000),
        Err(ColorSetError::ReservedBits(0b1000_0000))
    );
}

#[test]
fn catalog_preserves_complete_fixture_characteristics() {
    crate::compiler_activated_mana_tests::tap_for_fixed_color_mana_compiles_as_a_mana_ability();
    crate::compiler_activated_mana_tests::modal_dfc_back_land_compiles_its_tap_mana_ability();
    crate::compiler_modal_dfc_tests::modal_double_faced_lands_keep_distinct_mana_abilities();
    crate::compiler_modal_dfc_tests::modal_double_faced_keyword_is_confined_to_printed_face();
    crate::compiler_prototype::tests::characteristic_sets_and_rendering_round_trip();
    crate::compiler_prototype::tests::malformed_or_missing_insets_are_refused();
    let ruleset = default_ruleset().expect("ruleset");
    let cards: Vec<_> = VERTICAL_SLICE
        .lines()
        .map(|line| compile_oracle_fixture(line, &ruleset).expect("compiled fixture"))
        .collect();
    let ruleset = ruleset_for_cards(&ruleset, &cards).expect("content ruleset");
    let catalog = crate::build_catalog(cards, &ruleset).expect("catalog");

    assert_eq!(catalog.cards.len(), 11);
    assert_eq!(catalog.faces.len(), 11);
    assert_eq!(
        catalog.registries.supertypes.entries()[0].external_id,
        "Basic"
    );
    let bears = catalog
        .id_for_oracle("14c8f55d-d177-4c25-a931-ebeb9e6062a0")
        .and_then(|id| catalog.card(id))
        .expect("Grizzly Bears");
    let face = catalog.face(bears.default_face).expect("Bears face");
    assert_eq!(face.power, Some(NumberExpr::Constant(2)));
    assert_eq!(face.toughness, Some(NumberExpr::Constant(2)));
    assert_eq!(face.type_line.card_types.len(), 1);
    assert_eq!(face.type_line.subtypes.len(), 1);

    let forest = catalog
        .id_for_oracle("b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6")
        .and_then(|id| catalog.card(id))
        .and_then(|card| catalog.face(card.default_face))
        .and_then(|face| face.abilities.first())
        .and_then(|id| catalog.ability(*id))
        .expect("Forest mana ability");
    assert_eq!(forest.kind, AbilityKind::Activated);
    assert!(forest.traits.contains(&AbilityTrait::ManaAbility));
    assert_eq!(forest.active_zones.zones, vec![AbilityZone::Battlefield]);

    let bolt = catalog
        .id_for_oracle("4457ed35-7c10-48c8-9776-456485fdf070")
        .and_then(|id| catalog.card(id))
        .and_then(|card| catalog.face(card.default_face))
        .and_then(|face| face.abilities.first())
        .and_then(|id| catalog.ability(*id))
        .expect("Bolt spell ability");
    assert_eq!(bolt.kind, AbilityKind::Spell);
    assert_eq!(bolt.targets.len(), 1);
    assert!(bolt.programs.resolution.is_some());
}

#[test]
fn catalog_links_predicate_only_types_without_misclassifying_death_mana() {
    let base_ruleset = default_ruleset().expect("ruleset");
    let cards = [
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000180","name":"Generic Druid","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Human Druid","oracle_text":"Whenever an opponent casts an artifact spell, put a +1/+1 counter on this creature.","power":"1","toughness":"1"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000181","name":"Generic Construct","layout":"normal","mana_cost":"{4}","type_line":"Artifact Creature — Construct","oracle_text":"When this creature dies, add {C}{C}{C}{C}.","power":"4","toughness":"4"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000182","name":"Generic Host","layout":"normal","mana_cost":"{3}{B}{B}{B}","type_line":"Creature — Demon","oracle_text":"At the beginning of your upkeep, unless you pay {B}{B}{B}, tap this creature and sacrifice a land of an opponent's choice.","power":"5","toughness":"5"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000183","name":"Generic Red Field","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"Red creatures get +1/+1.\nWhenever a Mountain is tapped for mana, its controller adds an additional {R}."}"#,
    ]
    .into_iter()
    .map(|source| compile_oracle_fixture(source, &base_ruleset).expect("compiled card"))
    .collect::<Vec<_>>();
    let ruleset = ruleset_for_cards(&base_ruleset, &cards).expect("content ruleset");
    let catalog = crate::build_catalog(cards, &ruleset).expect("catalog");

    let construct = catalog
        .id_for_oracle("00000000-0000-4000-8000-000000000181")
        .and_then(|id| catalog.card(id))
        .and_then(|card| catalog.face(card.default_face))
        .and_then(|face| face.abilities.first())
        .and_then(|id| catalog.ability(*id))
        .expect("death-mana ability");
    assert_eq!(construct.kind, AbilityKind::Triggered);
    assert!(!construct.traits.contains(&AbilityTrait::ManaAbility));

    let triggered_mana = catalog
        .id_for_oracle("00000000-0000-4000-8000-000000000183")
        .and_then(|id| catalog.card(id))
        .and_then(|card| catalog.face(card.default_face))
        .and_then(|face| face.abilities.get(1))
        .and_then(|id| catalog.ability(*id))
        .expect("land-subtype triggered mana ability");
    assert_eq!(triggered_mana.kind, AbilityKind::Triggered);
    assert!(triggered_mana.traits.contains(&AbilityTrait::ManaAbility));
}

#[test]
fn catalog_preserves_structured_source_and_printing_facts() {
    let ruleset = default_ruleset().expect("ruleset");
    let source = r#"{"id":"00000000-0000-0000-0000-000000000020","oracle_id":"00000000-0000-0000-0000-000000000021","name":"Structured Bear","layout":"normal","mana_cost":"{1}{U}","type_line":"Creature — Bear","power":"2","toughness":"2","colors":["U"],"color_identity":["U"],"color_indicator":["U"],"produced_mana":[],"games":["paper"],"set":"tst","collector_number":"7","scryfall_uri":"https://example.invalid/card","all_parts":[{"id":"00000000-0000-0000-0000-000000000022","component":"token","name":"Bear Token","type_line":"Token Creature — Bear","uri":"https://example.invalid/token"}]}"#;
    let card = compile_oracle_fixture(source, &ruleset).expect("compiled source");
    let ruleset =
        ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("content ruleset");
    let catalog = crate::build_catalog(vec![card], &ruleset).expect("catalog");
    let card = &catalog.cards[0];
    let face = catalog.face(card.default_face).expect("face");
    let printing = catalog.printing(card.printing).expect("printing");
    let component = catalog.component(card.components[0]).expect("component");

    assert!(card.color_identity_is_explicit);
    assert!(face.colors_are_explicit);
    assert_eq!(face.color_indicator.expect("indicator").bits(), 0b10);
    assert_eq!(card.produced_mana, Some(Vec::new()));
    assert_eq!(printing.games, vec!["paper"]);
    assert_eq!(printing.set_code.as_deref(), Some("tst"));
    assert_eq!(
        component.external_id,
        "00000000-0000-0000-0000-000000000022"
    );
    crate::catalog_builder::hybrid_tests::colored_hybrid_symbols_keep_both_payment_colors();
    crate::catalog_builder::hybrid_tests::two_or_color_symbols_keep_the_generic_alternative();
}

#[test]
fn condition_programs_do_not_renumber_existing_programs() {
    let ruleset = default_ruleset().expect("ruleset");
    let cards: Vec<_> = VERTICAL_SLICE
        .lines()
        .map(|line| compile_oracle_fixture(line, &ruleset).expect("compiled fixture"))
        .collect();
    let content_ruleset = ruleset_for_cards(&ruleset, &cards).expect("content ruleset");
    let original = crate::build_catalog(cards.clone(), &content_ruleset).expect("catalog");

    let mut with_condition = cards;
    with_condition[0].abilities[0].condition_program = Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerCondition,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::default(),
        operations: Vec::new(),
    });
    let extended = crate::build_catalog(with_condition, &content_ruleset).expect("catalog");

    let published_programs = |catalog: &DefinitionCatalog| {
        catalog
            .abilities
            .iter()
            .map(|ability| {
                (
                    ability.programs.resolution,
                    ability.programs.continuous.clone(),
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(published_programs(&extended), published_programs(&original));
    assert_eq!(extended.programs.len(), original.programs.len() + 1);
}

#[test]
fn isolated_basic_land_conversion_catalog_retains_predicate_and_output_subtypes() {
    use crate::{BasicLandType, StaticOperation};

    let base = default_ruleset().expect("base ruleset");
    let types = [
        (BasicLandType::Plains, "Plains"),
        (BasicLandType::Island, "Islands"),
        (BasicLandType::Swamp, "Swamps"),
        (BasicLandType::Mountain, "Mountains"),
        (BasicLandType::Forest, "Forests"),
    ];
    for (from, from_text) in types {
        for (to, to_text) in types {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000000509",
                "name": "Isolated Terrain Conversion", "layout": "normal",
                "mana_cost": "{W}{U}", "type_line": "Enchantment",
                "oracle_text": format!("All {from_text} are {to_text}."),
            })
            .to_string();
            let card = compile_oracle_fixture(&source, &base).expect("compiled conversion");
            let cards = vec![card];
            let ruleset = ruleset_for_cards(&base, &cards).expect("content ruleset");
            let catalog = crate::build_catalog(cards.clone(), &ruleset)
                .expect("isolated catalog must not depend on an unrelated land card");
            let names: BTreeSet<_> = catalog
                .registries
                .subtypes
                .entries()
                .iter()
                .map(|entry| entry.external_id.as_str())
                .collect();
            assert_eq!(
                names,
                BTreeSet::from([from.oracle_name(), to.oracle_name()])
            );
            let from_id = catalog
                .registries
                .subtypes
                .id_for(from.oracle_name())
                .unwrap();
            let ability = &catalog.abilities[0];
            assert_eq!(ability.static_contributions[0].selector.subtypes, [from_id]);
            assert_eq!(
                crate::decode_static_operation(&cards[0].abilities[0].program),
                Ok(StaticOperation::SetBasicLandType(to))
            );
            let evidence = crate::draft_evidence(&cards).expect("evidence");
            let bytes = crate::OracleGrammarCompiler::shared()
                .expect("pinned grammar")
                .compile_cardpack_artifact(&source, &evidence)
                .expect("artifact");
            let loaded = crate::load_cardpack(&bytes).expect("roundtrip artifact");
            let artifact_ruleset = ruleset_for_cards(
                &crate::compiler_ruleset::stable_base_ruleset().expect("artifact base"),
                &cards,
            )
            .expect("artifact ruleset");
            let artifact_catalog =
                crate::build_catalog(cards, &artifact_ruleset).expect("artifact catalog");
            assert_eq!(loaded.catalog, artifact_catalog);
            assert_eq!(loaded.ruleset, artifact_ruleset);
        }
    }
}

#[test]
fn basic_land_effect_census_preserves_all_selector_subtypes() {
    use crate::{BasicLandType, EffectSpec};

    let base = default_ruleset().expect("base ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000510","name":"Generic Terrain Effect","layout":"normal","type_line":"Enchantment","oracle_text":"All Mountains are Plains."}"#;
    let card = compile_oracle_fixture(source, &base).expect("compiled conversion");
    let mut spec = card.abilities[0].spec.clone();
    let EffectSpec::StaticBasicLandType { selector, .. } = &spec.effects[0] else {
        panic!("expected typed land conversion");
    };
    let mut selector = selector.clone();
    selector.subtypes = vec!["Mountain".into(), "Desert".into()];
    for effect in [
        EffectSpec::StaticBasicLandType {
            land_type: BasicLandType::Plains,
            selector: selector.clone(),
            nonbasic_only: false,
        },
        EffectSpec::StaticAttachedPowerToughnessHalfControllerBasicLands {
            land_type: BasicLandType::Plains,
            selector,
        },
    ] {
        spec.effects = vec![effect];
        let actual = spec.referenced_subtypes().collect::<BTreeSet<_>>();
        assert_eq!(actual, BTreeSet::from(["Mountain", "Desert", "Plains"]));
    }
    assert_drk_packet_cards_admit_through_catalog_assembly();
}

fn assert_drk_packet_cards_admit_through_catalog_assembly() {
    let sources = [
        (
            "Goblin Shrine conditional static ability",
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000510","name":"Generic Mountain Goblin Shrine","layout":"normal","mana_cost":"{1}{R}{R}","type_line":"Enchantment — Aura","oracle_text":"Enchant land\nAs long as enchanted land is a basic Mountain, Goblin creatures get +1/+0."}"#,
        ),
        (
            "Goblin Shrine departure trigger",
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000511","name":"Generic Goblin Shrine Departure","layout":"normal","mana_cost":"{1}{R}{R}","type_line":"Enchantment — Aura","oracle_text":"Enchant land\nWhen this Aura leaves the battlefield, it deals 1 damage to each Goblin creature."}"#,
        ),
        (
            "Giant Shark",
            r#"{"oracle_id":"44a10a63-be9c-4f1d-aad6-b5337112bda5","name":"Giant Shark","layout":"normal","mana_cost":"{5}{U}","type_line":"Creature — Shark","oracle_text":"This creature can't attack unless defending player controls an Island.\nWhenever this creature blocks or becomes blocked by a creature that has been dealt damage this turn, this creature gets +2/+0 and gains trample until end of turn.\nWhen you control no Islands, sacrifice this creature.","power":"4","toughness":"4"}"#,
        ),
        (
            "Goblin Shrine",
            r#"{"oracle_id":"5e35df8a-2404-4b3b-888a-25d663bd4383","name":"Goblin Shrine","layout":"normal","mana_cost":"{1}{R}{R}","type_line":"Enchantment — Aura","oracle_text":"Enchant land\nAs long as enchanted land is a basic Mountain, Goblin creatures get +1/+0.\nWhen this Aura leaves the battlefield, it deals 1 damage to each Goblin creature."}"#,
        ),
        (
            "Fire and Brimstone",
            r#"{"oracle_id":"b1f857c5-cd22-4a4e-8039-1e7eeb3754d8","name":"Fire and Brimstone","layout":"normal","mana_cost":"{3}{W}{W}","type_line":"Instant","oracle_text":"Fire and Brimstone deals 4 damage to target player who attacked this turn and 4 damage to you."}"#,
        ),
        (
            "Eternal Flame",
            r#"{"oracle_id":"b3119f27-45fd-4411-8a09-5f8d3cd8d927","name":"Eternal Flame","layout":"normal","mana_cost":"{2}{R}{R}","type_line":"Sorcery","oracle_text":"Eternal Flame deals X damage to target opponent or planeswalker and half X damage, rounded up, to you, where X is the number of Mountains you control."}"#,
        ),
    ];
    let base = default_ruleset().expect("base ruleset");
    for (name, source) in sources {
        let card = compile_oracle_fixture(source, &base).expect(name);
        let ruleset = ruleset_for_cards(&base, std::slice::from_ref(&card)).expect(name);
        crate::build_catalog(vec![card], &ruleset)
            .unwrap_or_else(|error| panic!("{name}: {error}"));
    }
}

/// Legends source records for rule 704.5j: the supertype and the typed name
/// identity the engine groups by must survive compilation and rendering.
const LEGENDARY_SOURCE: &str = concat!(
    r#"{"oracle_id":"4a221518-c850-4e8a-a697-765c0a0e76e7","name":"Barktooth Warbeard","layout":"normal","mana_cost":"{4}{B}{R}{R}","type_line":"Legendary Creature — Human Warrior","oracle_text":"","power":"6","toughness":"5","colors":["B","R"],"set":"leg","collector_number":"221"}"#,
    "\n",
    r#"{"oracle_id":"64b1a2a2-d3ff-41c6-8d92-987ef29bb776","name":"Kasimir the Lone Wolf","layout":"normal","mana_cost":"{4}{W}{U}","type_line":"Legendary Creature — Human Warrior","oracle_text":"","power":"5","toughness":"3","colors":["U","W"],"set":"leg","collector_number":"237"}"#,
);

fn legendary_catalog() -> (DefinitionCatalog, vizier_rules::Ruleset) {
    let base = default_ruleset().expect("ruleset");
    let cards = LEGENDARY_SOURCE
        .lines()
        .map(|line| compile_oracle_fixture(line, &base).expect("compiled Legends card"))
        .collect::<Vec<_>>();
    let ruleset = ruleset_for_cards(&base, &cards).expect("content ruleset");
    let catalog = crate::build_catalog(cards, &ruleset).expect("catalog");
    (catalog, ruleset)
}

#[test]
fn legendary_supertype_compiles_and_renders_canonical_oracle() {
    use crate::{ReminderPolicy, RulesTextRenderer};

    let (catalog, _) = legendary_catalog();
    let legendary = catalog
        .registries
        .supertypes
        .id_for("Legendary")
        .expect("Legendary supertype");

    let mut names = Vec::new();
    for (oracle, name, power, toughness) in [
        (
            "4a221518-c850-4e8a-a697-765c0a0e76e7",
            "Barktooth Warbeard",
            6,
            5,
        ),
        (
            "64b1a2a2-d3ff-41c6-8d92-987ef29bb776",
            "Kasimir the Lone Wolf",
            5,
            3,
        ),
    ] {
        let card = catalog
            .id_for_oracle(oracle)
            .and_then(|id| catalog.card(id))
            .expect("Legends card");
        let face = catalog.face(card.default_face).expect("face");
        assert_eq!(face.type_line.supertypes, vec![legendary]);
        assert_eq!(face.type_line.card_types.len(), 1);
        assert_eq!(face.type_line.subtypes.len(), 2);
        assert_eq!(face.power, Some(NumberExpr::Constant(power)));
        assert_eq!(face.toughness, Some(NumberExpr::Constant(toughness)));
        assert_eq!(
            catalog
                .registries
                .card_names
                .get(card.name)
                .map(|entry| entry.external_id.as_str()),
            Some(name)
        );
        assert!(face.abilities.is_empty());
        // The rule keys on typed name identity, not on a rendered string.
        assert!(!names.contains(&card.name));
        names.push(card.name);

        let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
            .render_card(card.id)
            .plain_text(&catalog)
            .expect("rendered rules text");
        assert_eq!(
            rendered, "",
            "a vanilla Legends creature renders no rules text"
        );
    }
}

#[test]
fn legendary_supertype_artifact_oracle_roundtrip() {
    use crate::{ReminderPolicy, RulesTextRenderer};

    let base = default_ruleset().expect("ruleset");
    let cards = LEGENDARY_SOURCE
        .lines()
        .map(|line| compile_oracle_fixture(line, &base).expect("compiled Legends card"))
        .collect::<Vec<_>>();
    let artifact_ruleset = ruleset_for_cards(
        &crate::compiler_ruleset::stable_base_ruleset().expect("artifact base"),
        &cards,
    )
    .expect("artifact ruleset");
    let catalog = crate::build_catalog(cards.clone(), &artifact_ruleset).expect("artifact catalog");
    let evidence = crate::draft_evidence(&cards).expect("evidence");
    let bytes = crate::OracleGrammarCompiler::shared()
        .expect("pinned grammar")
        .compile_cardpack_artifact(LEGENDARY_SOURCE, &evidence)
        .expect("artifact");
    assert_eq!(
        crate::OracleGrammarCompiler::shared()
            .expect("pinned grammar")
            .compile_cardpack_artifact(LEGENDARY_SOURCE, &evidence)
            .expect("artifact"),
        bytes,
        "artifact bytes are deterministic"
    );
    let loaded = crate::load_cardpack(&bytes).expect("loaded artifact");
    assert_eq!(loaded.catalog, catalog);
    assert_eq!(loaded.ruleset, artifact_ruleset);
    assert_eq!(crate::encode_cardpack(&loaded).expect("re-encoded"), bytes);

    let legendary = loaded
        .catalog
        .registries
        .supertypes
        .id_for("Legendary")
        .expect("decoded Legendary supertype");
    for oracle in [
        "4a221518-c850-4e8a-a697-765c0a0e76e7",
        "64b1a2a2-d3ff-41c6-8d92-987ef29bb776",
    ] {
        let card = loaded
            .catalog
            .id_for_oracle(oracle)
            .and_then(|id| loaded.catalog.card(id))
            .expect("decoded Legends card");
        let face = loaded
            .catalog
            .face(card.default_face)
            .expect("decoded face");
        assert_eq!(face.type_line.supertypes, vec![legendary]);
        assert_eq!(
            RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
                .render_card(card.id)
                .plain_text(&loaded.catalog)
                .expect("rendered decoded rules text"),
            RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(card.id)
                .plain_text(&catalog)
                .expect("rendered source rules text")
        );
    }
}
