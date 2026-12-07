use crate::{
    BasicLandType, CardCastingRestriction, CardDefId, LoadedCardPack, ManaColor, ManaKind,
    ManaSymbol, OracleTextSidecar, ReminderPolicy, RulesTextCache, RulesTextErrorKind,
    RulesTextRenderer, RulesTextSubstitution, casting_restriction_text, color_name, load_cardpack,
    mana_kind_name, mana_symbol_text, parse_cardinal, parse_casting_restriction, parse_color_name,
    parse_mana_kind_name,
};
use crate::{
    CardSource, EffectRecipient, EffectSpec, NumberExpr, StructuredAbility, TargetSpec,
    TargetSpecPredicate, compile_json_line, compile_structured_card, default_ruleset,
    ruleset_for_cards,
};
const SUPPORTED_SOURCE: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/supported-playtest.jsonl"
));
#[path = "rules_text_activated_exile_tests.rs"]
mod activated_exile;
#[path = "rules_text_counter_payment_tests.rs"]
mod counter_payment;
#[path = "rules_text_damage_activation_tests.rs"]
mod damage_activation;
#[path = "rules_text_granted_ability_tests.rs"]
mod granted_ability;
#[path = "rules_text_payment_tests.rs"]
mod payment;
#[path = "rules_text_source_damage_tests.rs"]
mod source_damage;
fn unlimited_pack() -> LoadedCardPack {
    load_cardpack(include_bytes!(
        "../../../fixtures/cardpacks/unlimited-playtest.vzc"
    ))
    .expect("checked Unlimited cardpack")
}
fn supported_pack() -> LoadedCardPack {
    load_cardpack(include_bytes!(
        "../../../fixtures/cardpacks/supported-playtest.vzc"
    ))
    .expect("checked supported cardpack")
}

fn card_named(pack: &LoadedCardPack, name: &str) -> CardDefId {
    let name_id = pack
        .catalog
        .registries
        .card_names
        .id_for(name)
        .expect("registered card name");
    pack.catalog
        .cards
        .iter()
        .find(|card| card.name == name_id)
        .expect("named card")
        .id
}

#[test]
fn shared_color_and_mana_vocabulary_round_trips() {
    for color in [
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
        ManaColor::Colorless,
    ] {
        assert_eq!(parse_color_name(color_name(color)), Some(color));
    }
    for kind in [
        ManaKind::White,
        ManaKind::Blue,
        ManaKind::Black,
        ManaKind::Red,
        ManaKind::Green,
        ManaKind::Colorless,
    ] {
        assert_eq!(parse_mana_kind_name(mana_kind_name(kind)), Some(kind));
    }
    assert_eq!(mana_symbol_text(&ManaSymbol::Generic(12)), "{12}");
    assert_eq!(
        mana_symbol_text(&ManaSymbol::Hybrid(ManaKind::White, ManaKind::Blue)),
        "{W/U}"
    );
}

#[test]
fn shared_casting_restriction_vocabulary_round_trips() {
    crate::compiler_casting_attacked_tests::attacked_step_restriction_compiles_independently_and_round_trips();
    for restriction in [
        CardCastingRestriction::OpponentTurnBeforeAttackers,
        CardCastingRestriction::DeclareBlockersStep,
        CardCastingRestriction::CombatBeforeBlockers,
        CardCastingRestriction::BeforeCombatDamage,
        CardCastingRestriction::DeclareAttackersStep,
        CardCastingRestriction::BeforeBlockers,
        CardCastingRestriction::OpponentUpkeep,
    ] {
        assert_eq!(
            parse_casting_restriction(casting_restriction_text(restriction)),
            Some(restriction)
        );
    }
}

include!("rules_text_cardinal_tests.rs");

#[test]
fn every_unlimited_card_renders_source_blind() {
    let pack = unlimited_pack();
    assert_eq!(pack.catalog.cards.len(), 292);
    let renderer = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None);
    let failures = pack
        .catalog
        .cards
        .iter()
        .filter_map(|card| {
            let report = renderer.render_card(card.id);
            (!report.is_complete()).then_some((card.oracle_id.as_str(), report.errors))
        })
        .collect::<Vec<_>>();
    assert!(failures.is_empty(), "rendering gaps: {failures:#?}");
}

#[test]
fn every_supported_card_renders_source_blind() {
    let pack = supported_pack();
    let renderer = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None);
    let failures = pack
        .catalog
        .cards
        .iter()
        .filter_map(|card| {
            let report = renderer.render_card(card.id);
            (!report.is_complete()).then_some((card.oracle_id.as_str(), report.errors))
        })
        .collect::<Vec<_>>();
    assert!(failures.is_empty(), "rendering gaps: {failures:#?}");
}

#[test]
fn newly_published_semantic_shapes_render_exactly() {
    let pack = supported_pack();
    let renderer = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None);
    for name in [
        "Unstable Mutation",
        "Millstone",
        "Onulet",
        "Crumble",
        "Dwarven Weaponsmith",
        "Serendib Efreet",
        "Hurkyl's Recall",
        "El-Hajjâj",
        "Bottle of Suleiman",
        "Aladdin's Lamp",
        "Ebony Horse",
        "Eye for an Eye",
        "Mijae Djinn",
        "Primal Clay",
        "Reverse Polarity",
        "Rocket Launcher",
        "Sorceress Queen",
        "Titania's Song",
    ] {
        let expected = source_line(SUPPORTED_SOURCE, name);
        let expected = serde_json::from_str::<CardSource>(expected)
            .expect("source card")
            .oracle_text
            .expect("source Oracle text");
        let expected = canonical_oracle_text(&expected);
        let actual = renderer
            .render_card(card_named(&pack, name))
            .plain_text(&pack.catalog)
            .unwrap_or_else(|error| panic!("render {name}: {error:?}"));
        assert_eq!(actual, expected, "source-blind text for {name}");
    }
    let delayed_sources = [
        (
            r#"{"oracle_id":"17dbbca3-ac1c-4d4e-9618-3e66ac3ccd24","name":"Urza's Bauble","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{T}, Sacrifice this artifact: Look at a card at random in target player's hand. You draw a card at the beginning of the next turn's upkeep."}"#,
            "{T}, Sacrifice this artifact: Look at a card at random in target player's hand. You draw a card at the beginning of the next turn's upkeep.",
        ),
        (
            r#"{"oracle_id":"97ba11a1-16cd-47ee-a187-1e919c468e4e","name":"Barbed Sextant","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"{1}, {T}, Sacrifice this artifact: Add one mana of any color. Draw a card at the beginning of the next turn's upkeep."}"#,
            "{1}, {T}, Sacrifice this artifact: Add one mana of any color. Draw a card at the beginning of the next turn's upkeep.",
        ),
        (
            r#"{"oracle_id":"84f1e596-f56f-48c9-9bff-2c0bb2cea2d3","name":"Touch of Vitae","layout":"normal","mana_cost":"{2}{G}","type_line":"Instant","oracle_text":"Until end of turn, target creature gains haste and \"{0}: Untap this creature. Activate only once.\"\nDraw a card at the beginning of the next turn's upkeep."}"#,
            "Until end of turn, target creature gains haste and \"{0}: Untap this creature. Activate only once.\"\nDraw a card at the beginning of the next turn's upkeep.",
        ),
        (
            r#"{"oracle_id":"8079007c-a07a-4d71-bb08-e1dd215297de","name":"Blessed Wine","layout":"normal","mana_cost":"{1}{W}","type_line":"Instant","oracle_text":"You gain 1 life.\nDraw a card at the beginning of the next turn's upkeep."}"#,
            "You gain 1 life.\nDraw a card at the beginning of the next turn's upkeep.",
        ),
    ];
    let ruleset = default_ruleset().expect("base ruleset");
    for (source, expected) in delayed_sources {
        let compiled = crate::compile_oracle_fixture(source, &ruleset).expect("compile ICE card");
        let linked =
            ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "rendering gaps: {:#?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("canonical rules text"),
            expected
        );
    }
    activated_exile::activated_single_target_exile_renders_its_complete_cost();
}

#[test]
fn source_policy_reads_only_the_release_sidecar() {
    let pack = unlimited_pack();
    let card = card_named(&pack, "Chaos Orb");
    let oracle_id = pack.catalog.card(card).expect("card").oracle_id.clone();
    let sidecar = OracleTextSidecar::new(
        "2026-08-31",
        [(
            oracle_id,
            "Exact source text. (Historical reminder.)".to_owned(),
        )],
    )
    .expect("sidecar");
    let exact = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::Source)
        .with_source(&sidecar)
        .render_card(card);
    assert!(exact.is_complete());
    assert_eq!(
        exact.plain_text(&pack.catalog).expect("plain text"),
        "Exact source text. (Historical reminder.)"
    );

    let missing = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::Source).render_card(card);
    assert_eq!(
        missing.errors[0].kind,
        RulesTextErrorKind::MissingSourceText
    );
}

#[test]
fn current_text_applies_typed_words_and_keeps_land_mana_grouping() {
    let pack = unlimited_pack();
    let renderer = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None);

    let blast = card_named(&pack, "Blue Elemental Blast");
    let blast_face = pack
        .catalog
        .face(pack.catalog.card(blast).expect("blast").default_face)
        .expect("blast face");
    let shifted = renderer.render_current(
        blast_face.name,
        &blast_face.abilities,
        &[],
        &[RulesTextSubstitution::Color {
            from: ManaColor::Red,
            to: ManaColor::Green,
        }],
    );
    let shifted = shifted.plain_text(&pack.catalog).expect("shifted text");
    assert!(shifted.contains("green"), "{shifted}");
    assert!(!shifted.contains("red"), "{shifted}");

    let tundra = card_named(&pack, "Tundra");
    let tundra_face = pack
        .catalog
        .face(pack.catalog.card(tundra).expect("Tundra").default_face)
        .expect("Tundra face");
    let current = renderer.render_current(
        tundra_face.name,
        &tundra_face.abilities,
        &[],
        &[RulesTextSubstitution::BasicLandType {
            from: BasicLandType::Island,
            to: BasicLandType::Swamp,
        }],
    );
    assert!(current.is_complete(), "{:?}", current.errors);
    assert_eq!(current.blocks.len(), 1, "dual-land mana stays grouped");
    assert_eq!(
        current.plain_text(&pack.catalog).expect("current text"),
        "({T}: Add {W} or {U}.)"
    );
}

#[test]
fn standard_reminders_split_keyword_lines_but_none_groups_them() {
    let pack = unlimited_pack();
    let card = card_named(&pack, "Lord of the Pit");
    let compact = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None).render_card(card);
    let explained =
        RulesTextRenderer::new(&pack.catalog, ReminderPolicy::Standard).render_card(card);
    assert!(compact.blocks.len() < explained.blocks.len());
    let text = explained.plain_text(&pack.catalog).expect("reminder text");
    assert!(text.contains("This creature can't be blocked"), "{text}");
    assert!(text.contains("excess combat damage"), "{text}");
}

#[test]
fn current_text_cache_keys_every_semantic_input() {
    let pack = unlimited_pack();
    let card = card_named(&pack, "Blue Elemental Blast");
    let face = pack
        .catalog
        .face(pack.catalog.card(card).expect("card").default_face)
        .expect("face");
    let renderer = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None);
    let mut cache = RulesTextCache::default();

    let first = cache.render_current(
        pack.artifact_hash,
        &renderer,
        face.name,
        &face.abilities,
        &[],
        &[],
    );
    let repeated = cache.render_current(
        pack.artifact_hash,
        &renderer,
        face.name,
        &face.abilities,
        &[],
        &[],
    );
    assert_eq!(first, repeated);
    assert_eq!(cache.len(), 1);

    let shifted = cache.render_current(
        pack.artifact_hash,
        &renderer,
        face.name,
        &face.abilities,
        &[],
        &[RulesTextSubstitution::Color {
            from: ManaColor::Red,
            to: ManaColor::Green,
        }],
    );
    assert_ne!(first, shifted);
    assert_eq!(cache.len(), 2);
}

fn canonical_oracle_text(source: &str) -> String {
    crate::compiler_reminder::strip(source)
        .unwrap_or_else(|_| panic!("balanced Oracle reminder text"))
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join("\n")
}

fn source_line<'a>(source: &'a str, name: &str) -> &'a str {
    source
        .lines()
        .find(|line| {
            serde_json::from_str::<serde_json::Value>(line)
                .ok()
                .and_then(|value| value["name"].as_str().map(str::to_owned))
                .as_deref()
                == Some(name)
        })
        .unwrap_or_else(|| panic!("source for {name}"))
}

#[test]
fn backend_only_definition_renders_without_stored_prose() {
    let base_ruleset = default_ruleset().expect("base ruleset");
    let source = serde_json::from_str::<CardSource>(
        r#"{"oracle_id":"00000000-0000-0000-0000-00000000c0de","name":"Backend Volley","layout":"normal","mana_cost":"{2}{R}","type_line":"Instant"}"#,
    )
    .expect("structured source");
    let compiled = compile_structured_card(
        source,
        &[StructuredAbility {
            face_index: 0,
            ordinal: 0,
            ast: crate::ability_spec::spell_effects(
                vec![TargetSpec {
                    count_binding: crate::TargetCountBinding::Fixed,
                    minimum: 2,
                    maximum: 2,
                    predicate: TargetSpecPredicate::Any,
                    distinct: true,
                    chooser: crate::TargetChooser::AbilityController,
                }],
                vec![EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                    kind: (),
                    amount: NumberExpr::Constant(3),
                    recipient: EffectRecipient::Target,
                })],
                None,
            ),
        }],
        &base_ruleset,
    )
    .expect("backend-authored definition");
    let linked_ruleset =
        ruleset_for_cards(&base_ruleset, std::slice::from_ref(&compiled)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");

    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("plain text"),
        "Backend Volley deals 3 damage to each of two targets."
    );
}

#[test]
fn target_untap_step_restriction_renders_from_typed_actions_and_duration() {
    let base_ruleset = default_ruleset().expect("base ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000c0e0","name":"Generic Gremlin","layout":"normal","mana_cost":"{2}{B}","type_line":"Creature — Gremlin","oracle_text":"You may choose not to untap this creature during your untap step.\n{T}: Tap target artifact. It doesn't untap during its controller's untap step for as long as this creature remains tapped.","power":"1","toughness":"1"}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &base_ruleset).expect("compile untap restriction");
    let linked_ruleset =
        ruleset_for_cards(&base_ruleset, std::slice::from_ref(&compiled)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");

    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("canonical rules text"),
        "You may choose not to untap this creature during your untap step.\n{T}: Tap target artifact. It doesn't untap during its controller's untap step for as long as this creature remains tapped."
    );
    assert_optional_target_untap_rules_text_round_trips_from_typed_programs();
}

fn assert_optional_target_untap_rules_text_round_trips_from_typed_programs() {
    let base_ruleset = default_ruleset().expect("base ruleset");
    for source in [
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000401","name":"Any Golem","layout":"normal","mana_cost":"{6}","type_line":"Artifact Creature — Golem","oracle_text":"This creature doesn't untap during your untap step.\nAt the beginning of your upkeep, you may untap target tapped creature an opponent controls. If you do, untap this creature.","power":"5","toughness":"3"}"#,
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000402","name":"Any Talisman","layout":"normal","mana_cost":"{2}","type_line":"Artifact","oracle_text":"Whenever a player casts a red spell, you may pay {3}. If you do, untap target permanent."}"#,
    ] {
        let compiled =
            crate::compile_oracle_fixture(source, &base_ruleset).expect("compile optional untap");
        let linked_ruleset = ruleset_for_cards(&base_ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "rendering gaps: {:#?}", report.errors);
        let rendered = report.plain_text(&catalog).expect("canonical rules text");
        let expected = serde_json::from_str::<CardSource>(source)
            .expect("source card")
            .oracle_text
            .expect("source rules text");
        assert_eq!(rendered, expected);
    }
}

#[test]
fn generic_hand_size_change_preserves_proposal_and_subtraction_direction() {
    let base_ruleset = default_ruleset().expect("base ruleset");
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-00000000c0df","name":"Reverse Hand Gauge","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"At the beginning of your upkeep, you gain X life, where X is 3 minus the number of cards in your hand."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &base_ruleset).expect("compile hand-size change");
    assert_eq!(
        compiled.abilities[0].mechanic_id.as_str(),
        "trigger.upkeep_ability_controller_dynamic_hand_change"
    );
    let linked_ruleset =
        ruleset_for_cards(&base_ruleset, std::slice::from_ref(&compiled)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");

    let text = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
        .render_card(catalog.cards[0].id)
        .plain_text(&catalog)
        .expect("canonical hand-size text");
    assert_eq!(
        text,
        "At the beginning of your upkeep, you gain X life, where X is 3 minus the number of cards in your hand."
    );
}

#[test]
fn numeric_activation_condition_renders_independently_from_timing() {
    let base_ruleset = default_ruleset().expect("base ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000c0e1","name":"Generic Archive","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"{T}: Add {C}.\n{T}: Draw a card. Activate only if you have exactly seven cards in hand.","produced_mana":["C"]}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &base_ruleset).expect("conditional draw activation");
    let linked_ruleset =
        ruleset_for_cards(&base_ruleset, std::slice::from_ref(&compiled)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");

    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("canonical rules text"),
        "{T}: Add {C}.\n{T}: Draw a card. Activate only if you have exactly seven cards in hand."
    );
}

#[test]
fn mana_spend_restriction_renders_from_typed_card_type() {
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000812","name":"Generic Workshop","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"{T}: Add {C}{C}{C}. Spend this mana only to cast artifact spells.","produced_mana":["C"]}"#;
    let base_ruleset = default_ruleset().expect("base ruleset");
    let compiled =
        crate::compile_oracle_fixture(source, &base_ruleset).expect("compile restricted mana");
    let linked_ruleset =
        ruleset_for_cards(&base_ruleset, std::slice::from_ref(&compiled)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("canonical rules text"),
        "{T}: Add {C}{C}{C}. Spend this mana only to cast artifact spells."
    );
}

#[test]
fn triggered_keyword_grant_renders_target_and_next_step_duration() {
    let base_ruleset = default_ruleset().expect("base ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000e001","name":"Generic Forest Guide","layout":"normal","mana_cost":"{3}{G}","type_line":"Creature — Djinn","oracle_text":"At the beginning of your upkeep, target non-Wall creature an opponent controls gains forestwalk until your next upkeep.","power":"4","toughness":"5"}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &base_ruleset).expect("compile keyword trigger");
    assert_eq!(
        compiled.abilities[0].mechanic_id.as_str(),
        "continuous.grant_keyword"
    );
    let linked_ruleset =
        ruleset_for_cards(&base_ruleset, std::slice::from_ref(&compiled)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");

    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("canonical rules text"),
        "At the beginning of your upkeep, target non-Wall creature an opponent controls gains forestwalk until your next upkeep."
    );
}

#[test]
fn generic_upkeep_counter_clock_renders_without_stored_prose() {
    let base_ruleset = default_ruleset().expect("base ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000017a","name":"Any Doom Clock","layout":"normal","mana_cost":"{6}","type_line":"Artifact","oracle_text":"At the beginning of your upkeep, put a doom counter on this artifact.\nAt the beginning of your draw step, this artifact deals damage equal to the number of doom counters on it to each player.\n{4}: Remove a doom counter from this artifact. Any player may activate this ability but only during any upkeep step."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &base_ruleset).expect("compile upkeep counter clock");
    assert_eq!(
        compiled
            .abilities
            .iter()
            .map(|ability| ability.mechanic_id.as_str())
            .collect::<Vec<_>>(),
        [
            "counter.change_source",
            "counter.source_count_player_change",
            "counter.change_source",
        ]
    );
    let linked_ruleset =
        ruleset_for_cards(&base_ruleset, std::slice::from_ref(&compiled)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");

    let text = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
        .render_card(catalog.cards[0].id)
        .plain_text(&catalog)
        .expect("canonical upkeep counter text");
    let expected = serde_json::from_str::<CardSource>(source)
        .expect("source card")
        .oracle_text
        .expect("source text");
    assert_eq!(text, expected);
    assert_land_cap_renders_typed_depletion_rules();
    assert_combat_history_counter_renders_typed_rules();
}

fn assert_land_cap_renders_typed_depletion_rules() {
    let base_ruleset = default_ruleset().expect("base ruleset");
    let source = r#"{"oracle_id":"bfec4d0a-3792-4bc3-bae1-e639da5bb9a6","name":"Land Cap","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"This land doesn't untap during your untap step if it has a depletion counter on it.\nAt the beginning of your upkeep, remove a depletion counter from this land.\n{T}: Add {W} or {U}. Put a depletion counter on this land.","produced_mana":["U","W"]}"#;
    let compiled = crate::compile_oracle_fixture(source, &base_ruleset).expect("compile Land Cap");
    assert_eq!(
        compiled
            .abilities
            .iter()
            .map(|ability| ability.mechanic_id.as_str())
            .collect::<Vec<_>>(),
        [
            "turn.untap_restriction",
            "counter.change_source",
            "mana.add_and_change_source_counter",
        ]
    );
    let linked_ruleset =
        ruleset_for_cards(&base_ruleset, std::slice::from_ref(&compiled)).expect("linked ruleset");
    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).expect("evidence");
    crate::compile_oracle_fixture_artifact(source, &evidence)
        .expect("Land Cap artifact shape and rules text");
    let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "rendering gaps: {:#?}", report.errors);
    let text = report
        .plain_text(&catalog)
        .expect("canonical Land Cap rules text");
    assert_eq!(
        text,
        "This land doesn't untap during your untap step if it has a depletion counter on it.\nAt the beginning of your upkeep, remove a depletion counter from this land.\n{T}: Add {W} or {U}. Put a depletion counter on this land."
    );
}

fn assert_combat_history_counter_renders_typed_rules() {
    let base_ruleset = default_ruleset().expect("base ruleset");
    let history_source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000017c","name":"Any Combat History Creature","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Beast","oracle_text":"At the beginning of your upkeep, put a +1/+1 counter on this creature if it has blocked or been blocked since your last upkeep. Otherwise, remove a +1/+1 counter from it.","power":"1","toughness":"1"}"#;
    let history_compiled = crate::compile_oracle_fixture(history_source, &base_ruleset)
        .expect("compile combat-history counter");
    assert_eq!(
        history_compiled.abilities[0].mechanic_id,
        "counter.change_source_by_combat_history"
    );
    let history_ruleset = ruleset_for_cards(&base_ruleset, std::slice::from_ref(&history_compiled))
        .expect("linked combat-history ruleset");
    let history_catalog =
        crate::build_catalog(vec![history_compiled], &history_ruleset).expect("catalog");
    let history_text = RulesTextRenderer::new(&history_catalog, ReminderPolicy::None)
        .render_card(history_catalog.cards[0].id)
        .plain_text(&history_catalog)
        .expect("canonical combat-history counter text");
    assert_eq!(
        history_text,
        serde_json::from_str::<CardSource>(history_source)
            .expect("source card")
            .oracle_text
            .expect("source text")
    );
}

#[test]
fn staged_counter_payment_renders_without_stored_prose() {
    let base_ruleset = default_ruleset().expect("base ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000017b","name":"Any Wind Enchantment","layout":"normal","mana_cost":"{2}{G}{G}","type_line":"Enchantment","oracle_text":"At the beginning of your upkeep, put a wind counter on this enchantment, then sacrifice this enchantment unless you pay {G} for each wind counter on it. If you pay, this enchantment deals damage equal to the number of wind counters on it to each creature and each player."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &base_ruleset).expect("compile staged payment");
    assert_eq!(
        compiled.abilities[0].mechanic_id,
        "trigger.resolution_staged_counter_payment"
    );
    let linked_ruleset =
        ruleset_for_cards(&base_ruleset, std::slice::from_ref(&compiled)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");

    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    let text = report
        .plain_text(&catalog)
        .expect("canonical staged-payment text");
    let expected = serde_json::from_str::<CardSource>(source)
        .expect("source card")
        .oracle_text
        .expect("source text");
    assert_eq!(text, expected);
    let mut unguarded = catalog.clone();
    let mut changed = 0;
    for program in &mut unguarded.programs {
        for operation in &mut program.operations {
            if let vizier_rules::Operation::ValidateTarget { target_spec, .. } = operation
                && *target_spec == vizier_rules::CONTROLLED_SOURCE_OBJECT_TARGET_SPEC
            {
                *target_spec = vizier_rules::LIVE_SOURCE_OBJECT_TARGET_SPEC;
                changed += 1;
            }
        }
    }
    assert_eq!(changed, 1);
    assert!(
        !RulesTextRenderer::new(&unguarded, ReminderPolicy::None)
            .render_card(unguarded.cards[0].id)
            .is_complete(),
        "a bare move or uncontrolled sacrifice must not render as 'sacrifice this enchantment'"
    );
}

#[test]
fn generic_nonsacrificed_artifact_payment_draw_renders_without_stored_prose() {
    let base_ruleset = default_ruleset().expect("base ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000205","name":"Any Salvage Miter","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"Whenever an artifact you control is put into a graveyard from the battlefield, if it wasn't sacrificed, you may pay {3}. If you do, draw a card."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &base_ruleset).expect("compile salvage trigger");
    let linked_ruleset =
        ruleset_for_cards(&base_ruleset, std::slice::from_ref(&compiled)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");

    let text = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
        .render_card(catalog.cards[0].id)
        .plain_text(&catalog)
        .expect("canonical salvage text");
    let expected = serde_json::from_str::<CardSource>(source)
        .expect("source card")
        .oracle_text
        .expect("source text");
    assert_eq!(text, expected);
}

#[test]
fn generic_source_death_scheduled_token_renders_without_stored_prose() {
    let base_ruleset = default_ruleset().expect("base ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-00000000017b","name":"Any Delayed Egg","layout":"normal","mana_cost":"{3}{R}","type_line":"Creature — Bird Egg","oracle_text":"When this creature dies, create a 4/4 red Bird creature token with flying at the beginning of the next end step.","power":"0","toughness":"3"}"#;
    let compiled = crate::compile_oracle_fixture(source, &base_ruleset)
        .expect("compile scheduled token trigger");
    assert_eq!(
        compiled.abilities[0].mechanic_id,
        "turn.schedule_typed_effect"
    );
    let linked_ruleset =
        ruleset_for_cards(&base_ruleset, std::slice::from_ref(&compiled)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");

    let text = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
        .render_card(catalog.cards[0].id)
        .plain_text(&catalog)
        .expect("canonical scheduled token text");
    let expected = serde_json::from_str::<CardSource>(source)
        .expect("source card")
        .oracle_text
        .expect("source text");
    assert_eq!(text, expected);
}
#[test]
fn generic_last_drawn_card_cost_renders_without_stored_prose() {
    let base_ruleset = default_ruleset().expect("base ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000174","name":"Any Draw Ring","layout":"normal","mana_cost":"{6}","type_line":"Artifact","oracle_text":"{2}, {T}, Discard the last card you drew this turn: Draw a card."}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &base_ruleset).expect("compile last-drawn cost");
    assert!(matches!(
        compiled.abilities[0].spec.additional_costs.as_slice(),
        [crate::AdditionalCostSpec::Extension(
            crate::AdditionalCostExtension::DiscardLastCardDrawnThisTurn
        )]
    ));
    let linked_ruleset =
        ruleset_for_cards(&base_ruleset, std::slice::from_ref(&compiled)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");
    let text = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
        .render_card(catalog.cards[0].id)
        .plain_text(&catalog)
        .expect("canonical last-drawn cost text");
    let expected = serde_json::from_str::<CardSource>(source)
        .expect("source card")
        .oracle_text
        .expect("source text");
    assert_eq!(text, expected);
}
#[test]
fn permanent_tap_or_nontap_activation_triggers_render_from_typed_axes() {
    let base_ruleset = default_ruleset().expect("base ruleset");
    for source in [
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000245","name":"Generic Possession","layout":"normal","mana_cost":"{2}{B}","type_line":"Enchantment — Aura","oracle_text":"Enchant artifact\nWhenever enchanted artifact becomes tapped or a player activates an ability of enchanted artifact without {T} in its activation cost, this Aura deals 2 damage to that artifact's controller."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000246","name":"Generic Haunting","layout":"normal","mana_cost":"{3}{B}","type_line":"Enchantment","oracle_text":"Whenever an artifact becomes tapped or a player activates an artifact's ability without {T} in its activation cost, this enchantment deals 1 damage to that artifact's controller."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000247","name":"Generic Powerleech","layout":"normal","mana_cost":"{G}{G}","type_line":"Enchantment","oracle_text":"Whenever an artifact an opponent controls becomes tapped or an opponent activates an artifact's ability without {T} in its activation cost, you gain 1 life."}"#,
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000109","name":"Any Island Thoughtleech","layout":"normal","mana_cost":"{G}{G}","type_line":"Enchantment","oracle_text":"Whenever an Island an opponent controls becomes tapped, you may gain 1 life."}"#,
        r#"{"oracle_id":"00000000-0000-0000-0000-000000000110","name":"Any Wind Counter Enchantment","layout":"normal","mana_cost":"{2}{G}{G}","type_line":"Enchantment","oracle_text":"Whenever a permanent becomes tapped, put a wind counter on it.","keywords":[]}"#,
    ] {
        let compiled = crate::compile_oracle_fixture(source, &base_ruleset)
            .expect("compile interaction trigger");
        let linked_ruleset = ruleset_for_cards(&base_ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");
        let actual = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .expect("source-blind interaction text");
        let expected = serde_json::from_str::<CardSource>(source)
            .expect("source card")
            .oracle_text
            .expect("source text");
        assert_eq!(actual, expected);
    }
    let winds = r#"{"oracle_id":"ffeb792a-6df0-46c1-badc-4deb857f7d48","name":"Freyalise's Winds","layout":"normal","mana_cost":"{2}{G}{G}","type_line":"Enchantment","oracle_text":"Whenever a permanent becomes tapped, put a wind counter on it.\nIf a permanent with a wind counter on it would untap during its controller's untap step, remove all wind counters from it instead.","colors":["G"],"color_identity":["G"],"keywords":[]}"#;
    let compiled =
        crate::compile_oracle_fixture(winds, &base_ruleset).expect("compile Freyalise's Winds");
    assert_eq!(
        compiled
            .abilities
            .iter()
            .map(|ability| (ability.ordinal, ability.condition_program.is_some()))
            .collect::<Vec<_>>(),
        vec![(0, false), (1, false)]
    );
}
#[test]
fn unblocked_attacker_trigger_renders_from_the_combat_event_axis() {
    let base_ruleset = default_ruleset().expect("base ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000248","name":"Any Merchant","layout":"normal","mana_cost":"{U}","type_line":"Creature — Human","oracle_text":"Whenever this creature attacks and isn't blocked, you gain 2 life.","power":"0","toughness":"2"}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &base_ruleset).expect("compile unblocked trigger");
    let linked_ruleset =
        ruleset_for_cards(&base_ruleset, std::slice::from_ref(&compiled)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(
        report.errors.is_empty(),
        "rendering errors: {:?}",
        report.errors
    );
    let actual = report
        .plain_text(&catalog)
        .expect("source-blind unblocked trigger text");
    let expected = serde_json::from_str::<CardSource>(source)
        .expect("source card")
        .oracle_text
        .expect("source text");
    assert_eq!(actual, expected);
    let melee = r#"{"oracle_id":"00000000-0000-0000-0000-000000000250","name":"Generic Melee","layout":"normal","mana_cost":"{4}{R}","type_line":"Instant","oracle_text":"Cast this spell only during combat on your turn before blockers are declared.\nYou choose which creatures block this combat and how those creatures block.\nWhenever a creature attacks and isn't blocked this combat, untap it and remove it from combat."}"#;
    let compiled =
        crate::compile_oracle_fixture(melee, &base_ruleset).expect("compile blocker-control spell");
    let linked_ruleset =
        ruleset_for_cards(&base_ruleset, std::slice::from_ref(&compiled)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(
        report.errors.is_empty(),
        "rendering errors: {:?}",
        report.errors
    );
    assert_eq!(
        report
            .plain_text(&catalog)
            .expect("source-blind Melee text"),
        "Cast this spell only during combat on your turn before blockers are declared.\nYou choose which creatures block this combat and how those creatures block.\nWhenever a creature attacks and isn't blocked this combat, untap it and remove it from combat."
    );
    assert_assigned_card_rules_text_renders_from_typed_support();
}
fn assert_assigned_card_rules_text_renders_from_typed_support() {
    let base_ruleset = default_ruleset().expect("base ruleset");
    for (source, expected) in [
        (
            r#"{"oracle_id":"00000000-0000-0000-0000-000000000250","name":"Generic Cloak","layout":"normal","mana_cost":"{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature you control\nWhenever enchanted creature attacks and isn't blocked, you may have it assign no combat damage this turn. If you do, defending player discards a card at random.","colors":["U"],"keywords":["Enchant"]}"#,
            "Enchant creature you control\nWhenever enchanted creature attacks and isn't blocked, you may have it assign no combat damage this turn. If you do, defending player discards a card at random.",
        ),
        (
            r#"{"oracle_id":"00000000-0000-0000-0000-000000000251","name":"Generic Aggression","layout":"normal","mana_cost":"{1}{R}","type_line":"Enchantment — Aura","oracle_text":"Enchant non-Wall creature\nEnchanted creature has first strike and trample.\nAt the beginning of the end step of enchanted creature's controller, destroy that creature if it didn't attack this turn.","colors":["R"],"keywords":["Enchant"]}"#,
            "Enchant non-Wall creature\nEnchanted creature has first strike and trample.\nAt the beginning of the end step of enchanted creature's controller, destroy that creature if it didn't attack this turn.",
        ),
        (
            r#"{"oracle_id":"00000000-0000-0000-0000-000000000252","name":"Generic Soul Burn","layout":"normal","mana_cost":"{X}{B}{R}","type_line":"Sorcery","oracle_text":"Spend only black and/or red mana on X.\nGeneric Soul Burn deals X damage to any target. You gain life equal to the damage dealt, but not more than the amount of {B} spent on X, the player's life total before the damage was dealt, the planeswalker's loyalty before the damage was dealt, or the creature's toughness.","colors":["B","R"],"keywords":[]}"#,
            "Spend only black and/or red mana on X.\nGeneric Soul Burn deals X damage to any target. You gain life equal to the damage dealt, but not more than the amount of {B} spent on X, the player's life total before the damage was dealt, the planeswalker's loyalty before the damage was dealt, or the creature's toughness.",
        ),
        (
            r#"{"oracle_id":"00000000-0000-0000-0000-000000000253","name":"Generic Enduring Renewal","layout":"normal","mana_cost":"{2}{W}{W}","type_line":"Enchantment","oracle_text":"Play with your hand revealed.\nIf you would draw a card, reveal the top card of your library instead. If it's a creature card, put it into your graveyard. Otherwise, draw a card.\nWhenever a creature is put into your graveyard from the battlefield, return it to your hand.","colors":["W"],"keywords":[]}"#,
            "Play with your hand revealed.\nIf you would draw a card, reveal the top card of your library instead. If it's a creature card, put it into your graveyard. Otherwise, draw a card.\nWhenever a creature is put into your graveyard from the battlefield, return it to your hand.",
        ),
    ] {
        let compiled = crate::compile_oracle_fixture(source, &base_ruleset).expect("assigned card");
        let linked_ruleset = ruleset_for_cards(&base_ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");
        if source.contains("Generic Aggression") {
            assert!(catalog.abilities.iter().any(|ability| {
                ability
                    .trigger
                    .as_ref()
                    .is_some_and(|trigger| trigger.step == Some(crate::TriggerStep::End))
                    && ability
                        .traits
                        .contains(&crate::AbilityTrait::UsesAttachedObject)
            }));
        }
        if source.contains("Generic Cloak") {
            assert!(catalog.abilities.iter().any(|ability| {
                ability.trigger.as_ref().is_some_and(|trigger| {
                    trigger.event == crate::TriggerEventKind::AttackerUnblocked
                }) && ability
                    .programs
                    .resolution
                    .and_then(|id| catalog.program(id))
                    .is_some_and(|program| {
                        program.operations.iter().any(|operation| {
                            matches!(
                                operation,
                                vizier_rules::Operation::ApplyAction {
                                    kind: vizier_rules::ActionKind::CreateRuleEffect,
                                    ..
                                }
                            )
                        })
                    })
            }));
        }
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(
            report.errors.is_empty(),
            "source {source} rendering errors: {:?}",
            report.errors
        );
        assert_eq!(report.plain_text(&catalog).expect("rules text"), expected);
    }
}
#[test]
fn optional_sacrifice_fallback_renders_from_typed_resolution_axes() {
    let base_ruleset = default_ruleset().expect("base ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000249","name":"Any Artifact Demon","layout":"normal","mana_cost":"{4}{B}{B}","type_line":"Creature — Phyrexian Demon","oracle_text":"Flying\nFirst strike\nAt the beginning of your upkeep, you may sacrifice an artifact. If you don't, tap this creature and it deals 2 damage to you.","power":"6","toughness":"6","keywords":["Flying","First strike"]}"#;
    let compiled =
        crate::compile_oracle_fixture(source, &base_ruleset).expect("compile optional sacrifice");
    let linked_ruleset =
        ruleset_for_cards(&base_ruleset, std::slice::from_ref(&compiled)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(
        report.errors.is_empty(),
        "rendering errors: {:?}",
        report.errors
    );
    let actual = report
        .plain_text(&catalog)
        .expect("source-blind optional sacrifice text");
    assert_eq!(
        actual,
        "Flying, First strike\nAt the beginning of your upkeep, you may sacrifice an artifact. If you don't, tap this creature and it deals 2 damage to you."
    );
}
#[test]
fn adjusted_chosen_color_mana_renders_from_resolution_and_restriction() {
    let base_ruleset = default_ruleset().expect("base ruleset");
    let oracle = "As an additional cost to cast this spell, sacrifice a creature.\nAdd X mana of any one color, where X is 1 plus the sacrificed creature's mana value. Spend this mana only to cast creature spells.";
    let source = format!(
        r#"{{"oracle_id":"00000000-0000-4000-8000-000000000251","name":"Any Metamorphosis","layout":"normal","mana_cost":"{{G}}","type_line":"Sorcery","oracle_text":"{}"}}"#,
        oracle.replace('\n', "\\n")
    );
    let compiled =
        crate::compile_oracle_fixture(&source, &base_ruleset).expect("compile adjusted mana");
    let linked_ruleset =
        ruleset_for_cards(&base_ruleset, std::slice::from_ref(&compiled)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(
        report.errors.is_empty(),
        "rendering errors: {:?}",
        report.errors
    );
    assert_eq!(
        report.plain_text(&catalog).expect("source-blind text"),
        oracle
    );
}
#[test]
fn constrained_and_chosen_x_targets_render_without_stored_prose() {
    let base_ruleset = default_ruleset().expect("base ruleset");
    for source in [
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000328","name":"Generic Combat Land","layout":"normal","type_line":"Land — Desert","oracle_text":"{T}: Add {C}.\n{T}: This land deals 1 damage to target attacking creature. Activate only during the end of combat step."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000241","name":"Generic Upkeep Gate","layout":"normal","mana_cost":"{B}{B}","type_line":"Enchantment","oracle_text":"Sacrifice a creature: Destroy target artifact. Activate only during your upkeep and only once each turn."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000306","name":"Generic Candelabra","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"{X}, {T}: Untap X target lands."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000252","name":"Generic Counter Construct","layout":"normal","mana_cost":"{6}","type_line":"Artifact Creature — Construct","oracle_text":"This creature enters with three +1/+1 counters on it.\nRemove a +1/+1 counter from this creature: It deals 1 damage to any target.","power":"1","toughness":"1"}"#,
        r#"{"oracle_id":"65b3a40e-1d2b-4b24-996f-c935414ded7d","name":"Chromatic Armor","layout":"normal","mana_cost":"{1}{W}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nAs this Aura enters, choose a color.\nThis Aura enters with a sleight counter on it.\nPrevent all damage that would be dealt to enchanted creature by sources of the last chosen color.\n{X}: Put a sleight counter on this Aura and choose a color. X is the number of sleight counters on this Aura."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000307","name":"Generic Sky Catapult","layout":"normal","mana_cost":"{4}","type_line":"Artifact Creature — Construct","oracle_text":"{T}: This creature deals 1 damage to target creature with flying.","power":"2","toughness":"3"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000308","name":"Generic Undoing Stone","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"{6}, {T}: Return target permanent you both own and control to your hand."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000309","name":"Generic Bazaar","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"{T}: Draw two cards, then discard three cards."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000310","name":"Generic Sandstorm","layout":"normal","mana_cost":"{G}","type_line":"Instant","oracle_text":"Generic Sandstorm deals 1 damage to each attacking creature."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000313","name":"Generic Witches","layout":"normal","mana_cost":"{B}{B}","type_line":"Creature — Human Wizard","oracle_text":"{T}: This creature deals 1 damage to any target and 1 damage to any target of an opponent's choice.","power":"1","toughness":"3","colors":["B"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000321","name":"Any Jackal","layout":"normal","mana_cost":"{W}","type_line":"Creature — Jackal","oracle_text":"{W}: Target creature can't be regenerated this turn.","power":"1","toughness":"1","colors":["W"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000324","name":"Generic Artifact Circle","layout":"normal","mana_cost":"{1}{W}","type_line":"Enchantment","oracle_text":"{1}: The next time an artifact source of your choice would deal damage to you this turn, prevent that damage."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000325","name":"Generic Returning Ward","layout":"normal","mana_cost":"{6}","type_line":"Artifact","oracle_text":"{2}: Prevent the next 1 damage that would be dealt to any target this turn. Return this artifact to its owner's hand at the beginning of the next end step."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000326","name":"Generic Land Orb","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"Sacrifice a land: You gain 2 life."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000327","name":"Generic Lumberjack","layout":"normal","mana_cost":"{R}","type_line":"Creature — Orc","oracle_text":"{T}, Sacrifice a Forest: Add three mana in any combination of {R} and/or {G}.","power":"1","toughness":"1","produced_mana":["R","G"]}"#,
        // The split modes follow the printed colors, so an uncanonical order
        // compiles and renders in the order the card prints it.
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000331","name":"Generic Reversed Lumberjack","layout":"normal","mana_cost":"{G}","type_line":"Creature — Orc","oracle_text":"{T}, Sacrifice a Mountain: Add two mana in any combination of {G} and/or {R}.","power":"1","toughness":"1","produced_mana":["R","G"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000329","name":"Generic Shaman","layout":"normal","mana_cost":"{1}{B}","type_line":"Creature — Human Cleric","oracle_text":"{T}, Sacrifice a creature: Target creature gets +2/+2 until end of turn.\n{1}{U}{U}, Sacrifice a creature: Counter target creature spell.","power":"1","toughness":"1"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000330","name":"Generic Arch","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"This artifact enters tapped.\n{X}, {T}, Sacrifice this artifact: X target creatures with power 2 or less can't be blocked this turn."}"#,
    ] {
        let compiled = crate::compile_oracle_fixture(source, &base_ruleset)
            .expect("compile constrained target");
        let linked_ruleset = ruleset_for_cards(&base_ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(
            report.errors.is_empty(),
            "rendering errors: {:?}",
            report.errors
        );
        let actual = report
            .plain_text(&catalog)
            .expect("source-blind constrained target text");
        let expected = serde_json::from_str::<CardSource>(source)
            .expect("source card")
            .oracle_text
            .expect("source text");
        assert_eq!(actual, expected);
    }
}
#[test]
fn activation_timing_renders_independently_of_tracking() {
    use crate::{ActivationTiming as Timing, ActivationTracking as Tracking};
    let base_ruleset = default_ruleset().expect("base ruleset");
    let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000253","name":"Generic Timed Mana Source","layout":"normal","type_line":"Artifact","oracle_text":"{T}: Add {C}."}"#;
    let compiled = crate::compile_oracle_fixture(source, &base_ruleset).expect("mana source");
    let linked =
        ruleset_for_cards(&base_ruleset, std::slice::from_ref(&compiled)).expect("linked ruleset");
    let mut catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
    for (timing, phrase) in [
        (Timing::Any, ""),
        (
            Timing::during_step(crate::TriggerStep::Upkeep, true),
            "during your upkeep",
        ),
        (
            Timing::during_step(crate::TriggerStep::Upkeep, false),
            "during any upkeep step",
        ),
        (
            Timing::during_step(crate::TriggerStep::Draw, true),
            "during your draw step",
        ),
        (
            Timing::during_step(crate::TriggerStep::Draw, false),
            "during the draw step",
        ),
        (
            Timing::during_step(crate::TriggerStep::BeginningOfCombat, true),
            "during your beginning of combat step",
        ),
        (
            Timing::during_step(crate::TriggerStep::BeginningOfCombat, false),
            "during the beginning of combat step",
        ),
        (
            Timing::during_step(crate::TriggerStep::EndOfCombat, true),
            "during your end of combat step",
        ),
        (
            Timing::during_step(crate::TriggerStep::EndOfCombat, false),
            "during the end of combat step",
        ),
        (
            Timing::during_step(crate::TriggerStep::End, true),
            "during your end step",
        ),
        (
            Timing::during_step(crate::TriggerStep::End, false),
            "during the end step",
        ),
        (Timing::ControllerTurn, "during your turn"),
        (Timing::Sorcery, "as a sorcery"),
        (
            Timing::OpponentTurnBeforeAttackers,
            "during an opponent's turn, before attackers are declared",
        ),
        (Timing::Combat, "during combat"),
        (
            Timing::ContinuouslyControlledSinceTurnStart,
            "if you've controlled this artifact continuously since the beginning of your most recent turn",
        ),
    ] {
        for tracking in [
            Tracking::None,
            Tracking::ThisAbilityThisTurn,
            Tracking::OnceEachTurn,
        ] {
            let activation = catalog.abilities[0]
                .activation
                .as_mut()
                .expect("activation");
            activation.timing = timing;
            activation.tracking = tracking;
            let suffix = match (phrase.is_empty(), tracking == Tracking::OnceEachTurn) {
                (true, false) => String::new(),
                (true, true) => " Activate only once each turn.".to_owned(),
                (false, false) => format!(" Activate only {phrase}."),
                (false, true) => format!(" Activate only {phrase} and only once each turn."),
            };
            let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.errors.is_empty(), "{:?}", report.errors);
            assert_eq!(
                report.plain_text(&catalog).expect("typed activation text"),
                format!("{{T}}: Add {{C}}.{suffix}"),
                "{timing:?}, {tracking:?}",
            );
        }
    }
}
#[test]
fn generic_new_static_and_trigger_shapes_render_without_stored_prose() {
    crate::compiler_void::tests::void_compiles_renders_and_roundtrips();
    crate::compiler_infusion::tests::infusion_compiles_renders_and_roundtrips();
    crate::compiler_infusion::tests::trailing_condition_is_checked_at_resolution();
    crate::compiler_coven::tests::coven_forms_compile_roundtrip_and_render();
    crate::compiler_kicked_entry::tests::kicked_entry_variants_compile_render_and_roundtrip();
    crate::compiler_formidable::tests::activations_roundtrip_and_render_without_changing_their_effects();
    crate::compiler_ferocious::tests::ferocious_variants_compile_roundtrip_and_render();
    crate::compiler_corrupted::tests::corrupted_conditions_compile_render_and_roundtrip();
    crate::compiler_morbid::tests::morbid_compiles_renders_and_roundtrips_shared_typed_history();
    crate::compiler_raid::tests::conditional_discounts_preserve_programs_and_hashes();
    crate::compiler_celebration::tests::celebration_query_checks_its_operand_type();
    crate::compiler_disappear_tests::disappear_variants_render_and_roundtrip_the_shared_departure_guard();
    crate::compiler_disappear_tests::named_departure_counter_subjects_render_as_the_source();
    let base_ruleset = default_ruleset().expect("base ruleset");
    for source in [
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000902","name":"Any Frankenstein Monster","layout":"normal","mana_cost":"{X}{B}{B}","type_line":"Creature — Zombie","oracle_text":"As this creature enters, exile X creature cards from your graveyard. If you can't, put this creature into its owner's graveyard instead of onto the battlefield. For each creature card exiled this way, this creature enters with a +2/+0, +1/+1, or +0/+2 counter on it.","power":"0","toughness":"1"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000903","name":"Any Island Leviathan","layout":"normal","mana_cost":"{5}{U}{U}{U}{U}","type_line":"Creature — Leviathan","oracle_text":"Trample\nThis creature enters tapped and doesn't untap during your untap step.\nAt the beginning of your upkeep, you may sacrifice two Islands. If you do, untap this creature.\nThis creature can't attack unless you sacrifice two Islands. (This cost is paid as attackers are declared.)","power":"10","toughness":"10","keywords":["Trample"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000901","name":"Generic Healing Aura","layout":"normal","mana_cost":"{2}{W}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nThis Aura enters with four healing counters on it.\nRemove a healing counter from this Aura: Prevent the next 1 damage that would be dealt to enchanted creature this turn.\n{2}{W}: Put a healing counter on this Aura."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000180","name":"Any Smith","layout":"normal","mana_cost":"{1}{W}{W}","type_line":"Creature — Human Artificer","oracle_text":"{T}: Prevent the next 2 damage that would be dealt to target artifact creature this turn.","power":"2","toughness":"2","colors":["W"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000181","name":"Any Druid","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Human Druid","oracle_text":"Whenever an opponent casts an artifact spell, put a +1/+1 counter on this creature.","power":"1","toughness":"1","colors":["G"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000182","name":"Any Construct","layout":"normal","mana_cost":"{4}","type_line":"Artifact Creature — Construct","oracle_text":"When this creature dies, add {C}{C}{C}{C}.","power":"4","toughness":"4"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000187","name":"Any Chalice","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"Whenever a player casts an artifact spell, you may pay {1}. If you do, you gain 1 life."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000175","name":"Any Artifact Tax","layout":"normal","mana_cost":"{3}","type_line":"Enchantment","oracle_text":"All artifacts have \"At the beginning of your upkeep, sacrifice this artifact unless you pay {2}.\""}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000176","name":"Any Reluctant Raider","layout":"normal","mana_cost":"{1}{B}","type_line":"Creature — Human Rogue","oracle_text":"At the beginning of your end step, if this creature didn't attack this turn, it deals 2 damage to you unless it came under your control this turn.","power":"2","toughness":"3"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000177","name":"Any Magnetic Mountain","layout":"normal","mana_cost":"{1}{R}{R}","type_line":"Enchantment","oracle_text":"Blue creatures don't untap during their controllers' untap steps.\nAt the beginning of each player's upkeep, that player may choose any number of tapped blue creatures they control and pay {4} for each creature chosen this way. If the player does, untap those creatures."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000103","name":"Any Mudslide","layout":"normal","mana_cost":"{2}{R}","type_line":"Enchantment","oracle_text":"Creatures without flying don't untap during their controllers' untap steps.\nAt the beginning of each player's upkeep, that player may choose any number of tapped creatures without flying they control and pay {2} for each creature chosen this way. If the player does, untap those creatures."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000178","name":"Any War Machine","layout":"normal","mana_cost":"{7}","type_line":"Artifact Creature — Juggernaut","oracle_text":"At the beginning of your upkeep, this creature deals 3 damage to you unless you discard a card. If it deals damage to you this way, tap it.","power":"5","toughness":"5"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000183","name":"Any Polarity","layout":"normal","mana_cost":"{W}{W}","type_line":"Instant","oracle_text":"You gain X life, where X is twice the damage dealt to you so far this turn by artifacts.","colors":["W"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000184","name":"Any Launcher","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{2}: This artifact deals 1 damage to any target. Destroy this artifact at the beginning of the next end step. Activate only if you've controlled this artifact continuously since the beginning of your most recent turn."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000185","name":"Any Base Setter","layout":"normal","mana_cost":"{1}{B}{B}","type_line":"Creature — Human Wizard","oracle_text":"{T}: Target creature other than this creature has base power and toughness 0/2 until end of turn.","power":"1","toughness":"1"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000186","name":"Any Combat Horse","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"{2}, {T}: Untap target attacking creature you control. Prevent all combat damage that would be dealt to and dealt by that creature this turn."}"#,
        r#"{"oracle_id":"c5ba0f0f-65c5-4ffa-987a-f320b401ec8f","name":"Warning","layout":"normal","mana_cost":"{W}","type_line":"Instant","oracle_text":"Prevent all combat damage that would be dealt by target attacking creature this turn.","colors":["W"],"keywords":[]}"#,
        r#"{"oracle_id":"d8fd7a34-8418-4e98-b79b-119c4348c667","name":"Incinerate","layout":"normal","mana_cost":"{1}{R}","type_line":"Instant","oracle_text":"Incinerate deals 3 damage to any target. A creature dealt damage this way can't be regenerated this turn.","colors":["R"],"keywords":[]}"#,
        r#"{"oracle_id":"ad5e2cb0-00d7-4dad-b20e-23bd41ada398","name":"Prismatic Ward","layout":"normal","mana_cost":"{1}{W}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nAs this Aura enters, choose a color.\nPrevent all damage that would be dealt to enchanted creature by sources of the chosen color.","colors":["W"],"keywords":["Enchant"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000260","name":"Any Artifact Ward","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Treefolk","oracle_text":"Prevent all damage that would be dealt to this creature by artifact sources.","power":"3","toughness":"5","keywords":[]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000261","name":"Any Artifact Pixie","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Faerie","oracle_text":"This creature can't be blocked by artifact creatures.\nPrevent all damage that would be dealt to this creature by artifact creatures.","power":"2","toughness":"1","keywords":[]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000262","name":"Any Caravan","layout":"normal","mana_cost":"{W}","type_line":"Creature — Camel","oracle_text":"Banding\nAs long as this creature is attacking, prevent all damage Deserts would deal to this creature and to creatures banded with this creature.","power":"0","toughness":"1","keywords":["Banding"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000263","name":"Any Nomad","layout":"normal","mana_cost":"{2}{R}","type_line":"Creature — Human Nomad","oracle_text":"Desertwalk\nPrevent all damage that would be dealt to this creature by Deserts.","power":"2","toughness":"2","keywords":["Landwalk","Desertwalk"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000264","name":"Any Life Anchor","layout":"normal","mana_cost":"{2}{R}{R}","type_line":"Creature — Human","oracle_text":"Damage that would reduce your life total to less than 1 reduces it to 1 instead.","power":"0","toughness":"1","keywords":[]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000265","name":"Any Artifact Martyr","layout":"normal","mana_cost":"{3}{W}{W}","type_line":"Creature — Human","oracle_text":"As long as this creature is untapped, all damage that would be dealt to you by artifacts is dealt to this creature instead.","power":"1","toughness":"6","keywords":[]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000266","name":"Any Toll Raider","layout":"normal","mana_cost":"{2}{B}","type_line":"Creature — Ogre","oracle_text":"Whenever this creature attacks, it deals 3 damage to you unless you pay {2}.","power":"3","toughness":"2","keywords":[]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000267","name":"Any Avenger","layout":"normal","mana_cost":"{W}","type_line":"Creature — Human","oracle_text":"When this creature dies, destroy all creatures blocking or blocked by it. They can't be regenerated.","power":"0","toughness":"1","keywords":[]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000268","name":"Any Djinn","layout":"normal","mana_cost":"{2}{U}{U}","type_line":"Creature — Djinn","oracle_text":"Flying\nAt the beginning of your upkeep, sacrifice a land. If you sacrifice an Island this way, this creature deals 3 damage to you.\nWhen you control no lands, sacrifice this creature.","power":"5","toughness":"6","keywords":["Flying"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000269","name":"Any Honey","layout":"normal","mana_cost":"{G}","type_line":"Enchantment","oracle_text":"At the beginning of your upkeep, destroy the creature with the least power. It can't be regenerated. If two or more creatures are tied for least power, you choose one of them."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000270","name":"Any Wandering Ogre","layout":"normal","mana_cost":"{G}","type_line":"Creature — Ogre","oracle_text":"At the beginning of your upkeep, if a player has more life than each other player, the player with the most life gains control of this creature.","power":"2","toughness":"2","colors":["G"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000271","name":"Any Attack Formation","layout":"normal","mana_cost":"{1}{W}{W}","type_line":"Instant","oracle_text":"Attacking creatures get +2/+0 until end of turn.","colors":["W"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000272","name":"Any Block Formation","layout":"normal","mana_cost":"{2}{W}","type_line":"Instant","oracle_text":"Blocking creatures get +0/+3 until end of turn.","colors":["W"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000273","name":"Any Wing Binder","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"{T}: Target creature with flying has base power 0 until end of turn."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000274","name":"Any War Singer","layout":"normal","mana_cost":"{4}","type_line":"Creature — Plant","oracle_text":"{T}: Target attacking creature has base power 0 until end of turn.","power":"0","toughness":"3"}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000275","name":"Any Sandals","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{2}, {T}: Target creature gains islandwalk until end of turn. When that creature dies this turn, destroy this artifact."}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000276","name":"Any Modal Avenger","layout":"normal","mana_cost":"{6}","type_line":"Artifact Creature — Shapeshifter","oracle_text":"{0}: This creature gets -1/-1 and gains your choice of banding, flying, first strike, or trample until end of turn.","power":"4","toughness":"4"}"#,
    ] {
        let compiled = compile_json_line(source, &base_ruleset).expect("compile generic card");
        let linked_ruleset = ruleset_for_cards(&base_ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "rendering gaps: {:#?}", report.errors);
        let text = report.plain_text(&catalog).expect("canonical rules text");
        let expected = serde_json::from_str::<CardSource>(source)
            .expect("source card")
            .oracle_text
            .expect("source text");
        assert_eq!(text, expected);
    }
    for source in [
        r#"{"oracle_id":"39229fbc-1296-4ac7-9f79-65c6f0d09991","name":"Caribou Range","layout":"normal","mana_cost":"{2}{W}","type_line":"Enchantment — Aura","oracle_text":"Enchant land you control\nEnchanted land has \"{W}{W}, {T}: Create a 0/1 white Caribou creature token.\"\nSacrifice a Caribou token: You gain 1 life."}"#,
        r#"{"oracle_id":"123880ad-7b54-4ab0-82eb-c78b12ab89a7","name":"Hot Springs","layout":"normal","mana_cost":"{1}{G}","type_line":"Enchantment — Aura","oracle_text":"Enchant land you control\nEnchanted land has \"{T}: Prevent the next 1 damage that would be dealt to any target this turn.\""}"#,
        r#"{"oracle_id":"80459049-bd89-4736-82f8-03c603644033","name":"Errant Minion","layout":"normal","mana_cost":"{2}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nAt the beginning of the upkeep of enchanted creature's controller, that player may pay any amount of mana. This Aura deals 2 damage to that player. Prevent X of that damage, where X is the amount of mana that player paid this way.","colors":["U"],"keywords":["Enchant"]}"#,
        r#"{"oracle_id":"91fbffd1-0886-45fa-bf3e-4c9864458431","name":"Earthlore","layout":"normal","mana_cost":"{G}","type_line":"Enchantment — Aura","oracle_text":"Enchant land you control\nTap enchanted land: Target blocking creature gets +1/+2 until end of turn. Activate only if enchanted land is untapped."}"#,
        r#"{"oracle_id":"8af3b981-6eda-46b0-a7b8-226bc719d137","name":"Minion of Leshrac","layout":"normal","mana_cost":"{4}{B}{B}{B}","type_line":"Creature — Demon Minion","oracle_text":"Protection from black\nAt the beginning of your upkeep, this creature deals 5 damage to you unless you sacrifice a creature other than this creature. If this creature deals damage to you this way, tap it.\n{T}: Destroy target creature or land.","power":"5","toughness":"5","keywords":["Protection"]}"#,
    ] {
        let compiled = compile_json_line(source, &base_ruleset).expect("assigned card");
        let linked_ruleset = ruleset_for_cards(&base_ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked_ruleset).expect("catalog");
        let report =
            RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
        assert!(
            report.is_complete(),
            "assigned card errors: {:#?}",
            report.errors
        );
        let text = report.plain_text(&catalog).expect("assigned card text");
        let expected = serde_json::from_str::<CardSource>(source)
            .expect("assigned source")
            .oracle_text
            .expect("assigned source text");
        assert_eq!(text, expected);
    }
    crate::compiler_static_damage::assert_prismatic_ward_compiles_to_chosen_color_restriction();
}
#[test]
fn canonical_regeneration_sources_round_trip() {
    let base_ruleset = default_ruleset().expect("ruleset");
    for (source, name) in [
        (
            include_str!("../../../fixtures/cards/sets/DRK/candidates.jsonl"),
            "Drowned",
        ),
        (
            include_str!("../../../fixtures/cards/sets/FEM/candidates.jsonl"),
            "Draconian Cylix",
        ),
        (
            include_str!("../../../fixtures/cards/sets/ARN/candidates.jsonl"),
            "Hurr Jackal",
        ),
    ] {
        let line = source_line(source, name);
        let original =
            crate::compile_oracle_fixture(line, &base_ruleset).expect("complete canonical ability");
        assert_eq!(
            original.abilities.len(),
            1,
            "{name} has one complete printed activation"
        );
        let evidence =
            crate::draft_evidence(std::slice::from_ref(&original)).expect("draft evidence");
        let bytes =
            crate::compile_oracle_fixture_artifact(line, &evidence).expect("verified artifact");
        let loaded = load_cardpack(&bytes).expect("decode canonical ability");
        assert_eq!(crate::encode_cardpack(&loaded).expect("re-encode"), bytes);
        assert_eq!(loaded.artifact_hash, crate::artifact_hash(&bytes));
        let report = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
            .render_card(card_named(&loaded, name));
        assert!(report.errors.is_empty(), "{name}: {:?}", report.errors);
        let rendered = report
            .plain_text(&loaded.catalog)
            .expect("source-blind Oracle rendering");
        let source: serde_json::Value = serde_json::from_str(line).expect("pinned source");
        assert_eq!(
            rendered,
            source["oracle_text"].as_str().unwrap(),
            "exact Oracle for {name}"
        );
    }
}
#[test]
fn target_pump_rendering_preserves_source_disposition_costs() {
    use crate::compiler_activated_tests::activation_cost_source;
    let ruleset = default_ruleset().expect("ruleset");
    for identity in [870, 871] {
        for (suffix, disposition) in [
            ("", crate::ActivationSourceDisposition::None),
            (
                ", Sacrifice this artifact",
                crate::ActivationSourceDisposition::Sacrifice,
            ),
            (
                ", Exile this artifact",
                crate::ActivationSourceDisposition::Exile,
            ),
        ] {
            let cost = format!("{{1}}, {{T}}{suffix}");
            let effect = "Target creature gets +2/+2 until end of turn.";
            let source = activation_cost_source(&cost, effect, identity);
            let original = crate::compile_oracle_fixture(&source, &ruleset).expect("compile cost");
            let linked =
                ruleset_for_cards(&ruleset, std::slice::from_ref(&original)).expect("link");
            let catalog = crate::build_catalog(vec![original.clone()], &linked).expect("catalog");
            let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id)
                .plain_text(&catalog)
                .expect("render typed cost");
            assert_eq!(rendered, format!("{cost}: {effect}"));
            let activation = original.abilities[0].spec.activation.as_ref().unwrap();
            assert_eq!(activation.source_disposition, disposition);
            assert!(activation.taps_source);
            assert_eq!(
                activation.mana_cost,
                Some(crate::ManaCostExpr {
                    symbols: vec![ManaSymbol::Generic(1)],
                })
            );
            assert!(original.abilities[0].spec.additional_costs.is_empty());
            assert_eq!(
                original.abilities[0].spec.effects,
                vec![EffectSpec::Pump {
                    power: NumberExpr::Constant(2),
                    toughness: NumberExpr::Constant(2),
                    recipient: EffectRecipient::Target,
                }]
            );
            assert_eq!(
                original.abilities[0].spec.duration,
                Some(crate::EffectDuration::UntilEndOfTurn)
            );
        }
    }
}
/// A zero modifier takes the sign of its nonzero partner, as Oracle text
/// writes `-2/-0` rather than `-2/+0`.
#[test]
fn negative_target_pump_renders_a_signed_zero_modifier() {
    use crate::compiler_activated_tests::activation_cost_source;
    let ruleset = default_ruleset().expect("ruleset");
    for (identity, effect) in [
        (872, "Target creature gets -2/-0 until end of turn."),
        (873, "Target creature gets -0/-2 until end of turn."),
    ] {
        let source = activation_cost_source("{T}", effect, identity);
        let compiled =
            crate::compile_oracle_fixture(&source, &ruleset).expect("compile negative pump");
        let linked = ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("link");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let rendered = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .expect("render negative pump");
        assert_eq!(rendered, format!("{{T}}: {effect}"));
    }
}
#[test]
fn targeted_damage_rendering_preserves_source_disposition_costs() {
    use crate::compiler_activated_tests::activation_cost_source;
    use crate::compiler_activated_tests::cost_assertions::AEOLIPILE_SOURCE;
    damage_activation::damage_and_activation_contracts_survive_codec_and_text_round_trips();
    source_damage::assert_artifact_text(
        AEOLIPILE_SOURCE,
        "{1}, {T}, Sacrifice this artifact: It deals 2 damage to any target.",
    );
    for identity in [886, 887] {
        for subject in ["It", "This artifact"] {
            let cost = "{1}, {T}, Sacrifice this artifact";
            let source = activation_cost_source(
                cost,
                &format!("{subject} deals 2 damage to any target."),
                identity,
            );
            source_damage::assert_artifact_text(
                &source,
                "{1}, {T}, Sacrifice this artifact: It deals 2 damage to any target.",
            );
        }
    }
    for (cost, subject) in [
        ("{1}, {T}", "This artifact"),
        ("{1}, {T}, Remove a +1/+1 counter from this artifact", "It"),
        ("{1}, {T}, Sacrifice an artifact", "This artifact"),
        ("{1}, {T}, Exile this artifact", "This artifact"),
    ] {
        let effect = format!("{subject} deals 2 damage to any target.");
        source_damage::assert_artifact_text(
            &activation_cost_source(cost, &effect, 888),
            &format!("{cost}: {effect}"),
        );
    }
    let spell = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000889", "name": "Generic Damage Spell",
        "layout": "normal", "type_line": "Instant", "mana_cost": "{R}",
        "oracle_text": "Generic Damage Spell deals 2 damage to any target.",
    })
    .to_string();
    source_damage::assert_artifact_text(
        &spell,
        "Generic Damage Spell deals 2 damage to any target.",
    );
}
