//! Full-source admission and paired runtime proof for the subtype-union lord.
use vizier_compliance::{ExecutionPath, execute_source, execute_source_with_path};
use vizier_content_magic::{
    CardCompilerInput, CardSource, OracleGrammarCompiler, ReminderPolicy, RulesTextRenderer,
    StaticControllerScope, StaticObjectRelation, StaticSelectorDefinition, StaticTypeMatch,
    compile_inputs, default_ruleset, draft_evidence, load_cardpack,
};

const SOURCE: &str = include_str!("../../../fixtures/cards/foundation-companion-real.jsonl");
const COMPANION: &str =
    include_str!("../../../compliance/cases/foundation/companion/condition-3.mtg");
const STATIC_CASE: &str = r#"
compliance = 3;
id = "test.kaheera.static";
case = "Kaheera grants one bonus to each matching creature";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
definitions {
  card @dual { name = "Test Cat Beast"; types = [creature]; subtypes = [Cat, Beast]; power = 2; toughness = 2; }
  card @bear { name = "Test Bear"; types = [creature]; subtypes = [Bear]; power = 2; toughness = 2; }
}
state {
  turn { number = 3; active = A; phase = precombat_main; step = none; upcoming = [B, A]; }
  priority { holder = A; started_with = A; passed = []; }
  card "Kaheera, the Orphanguard" as $lord { owner = A; zone = battlefield; controlled_since = before_current_turn; }
  card @dual as $dual { owner = A; zone = battlefield; controlled_since = before_current_turn; }
  card @dual as $enemy { owner = B; zone = battlefield; controlled_since = before_current_turn; }
  card @bear as $bear { owner = A; zone = battlefield; controlled_since = before_current_turn; }
}
actions { A attack [$lord, $dual, $bear] at B hold; }
"#;

#[test]
fn full_oracle_source_is_admitted_and_rules_text_round_trips() {
    let (source_line, source) = SOURCE
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| (line, serde_json::from_str::<CardSource>(line).unwrap()))
        .find(|(_, source)| source.name == "Kaheera, the Orphanguard")
        .expect("Kaheera source");
    let compiled = compile_inputs(
        vec![CardCompilerInput::Oracle(source.clone())],
        &default_ruleset().unwrap(),
    )
    .unwrap();
    let evidence = draft_evidence(&compiled).unwrap();
    let artifact = OracleGrammarCompiler::shared()
        .unwrap()
        .compile_cardpack_artifact(source_line, &evidence)
        .unwrap();
    let loaded = load_cardpack(&artifact).unwrap();
    let rendered = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id)
        .plain_text(&loaded.catalog)
        .unwrap();
    let expected = source.oracle_text.unwrap().replace(
        " (If this card is your chosen companion, you may put it into your hand from outside the game for {3} as a sorcery.)", "");
    assert_eq!(rendered, expected);
    let mut subtypes: Vec<_> = ["Cat", "Elemental", "Nightmare", "Dinosaur", "Beast"]
        .iter()
        .map(|name| loaded.catalog.registries.subtypes.id_for(name).unwrap())
        .collect();
    subtypes.sort_unstable();
    let expected_selector = StaticSelectorDefinition {
        permanent_types: vec![
            loaded
                .catalog
                .registries
                .card_types
                .id_for("Creature")
                .unwrap(),
        ],
        type_match: StaticTypeMatch::Any,
        excluded_permanent_types: Vec::new(),
        subtypes,
        supertype: None,
        color: None,
        color_negated: false,
        controller: StaticControllerScope::SourceController,
        tapped: None,
        source_tapped: None,
        object_filter: None,
        attacking: false,
        blocking: false,
        object_relation: StaticObjectRelation::OtherThanSource,
        predicate: None,
    };
    let selectors: Vec<_> = loaded
        .catalog
        .abilities
        .iter()
        .flat_map(|ability| &ability.static_contributions)
        .filter(|contribution| contribution.selector.subtypes.len() == 5)
        .collect();
    assert!(!selectors.is_empty(), "missing five-subtype contribution");
    for contribution in selectors {
        let mut selector = contribution.selector.clone();
        selector.subtypes.sort_unstable();
        assert_eq!(selector, expected_selector);
    }
}

#[test]
fn union_bonus_and_vigilance_agree_through_recipient_boundary() {
    let native = execute_source(STATIC_CASE.as_bytes(), "kaheera-static");
    assert_eq!(
        native.code,
        0,
        "{}",
        String::from_utf8_lossy(&native.output)
    );
    let recipient = execute_source_with_path(
        STATIC_CASE.as_bytes(),
        "kaheera-static",
        ExecutionPath::PlayerView,
    );
    assert_eq!(
        recipient.code,
        0,
        "{}",
        String::from_utf8_lossy(&recipient.output)
    );
    assert_eq!(recipient.output, native.output);
    let observation = String::from_utf8(native.output).unwrap();
    for fact in [
        "$lord.power = 3;",
        "$lord.toughness = 2;",
        "$dual.power = 3;",
        "$dual.toughness = 3;",
        "$dual.tapped = false;",
        "$enemy.power = 2;",
        "$enemy.toughness = 2;",
        "$bear.power = 2;",
        "$bear.tapped = true;",
    ] {
        assert!(
            observation.lines().any(|line| line == fact),
            "missing {fact} in {observation}"
        );
    }
}

#[test]
fn real_companion_fixture_agrees_through_recipient_boundary() {
    let native = execute_source(COMPANION.as_bytes(), "kaheera-companion");
    assert_eq!(
        native.code,
        0,
        "{}",
        String::from_utf8_lossy(&native.output)
    );
    let recipient = execute_source_with_path(
        COMPANION.as_bytes(),
        "kaheera-companion",
        ExecutionPath::PlayerView,
    );
    assert_eq!(
        recipient.code,
        0,
        "{}",
        String::from_utf8_lossy(&recipient.output)
    );
    assert_eq!(recipient.output, native.output);
    let observation = String::from_utf8(native.output).unwrap();
    let expected = include_str!("../../../compliance/cases/foundation/companion/condition-3.check");
    for fact in expected
        .lines()
        .filter(|line| !line.is_empty() && *line != "legal;")
    {
        assert!(
            observation.lines().any(|line| line == fact),
            "missing {fact} in {observation}"
        );
    }
}
