//! Full pinned Oracle source, companion admission, and copied-spell behavior.
use vizier_compliance::{ExecutionPath, execute_source, execute_source_with_path};
use vizier_content_magic::{
    CardCompilerInput, CardSource, OracleGrammarCompiler, ReminderPolicy, RulesTextRenderer,
    compile_inputs, default_ruleset, draft_evidence, load_cardpack,
};

const SOURCE: &str = include_str!("../../../fixtures/cards/foundation-companion-lutri.jsonl");
const COMPANION: &str =
    include_str!("../../../compliance/cases/foundation/companion/condition-6.mtg");
const COPY: &str = r#"
compliance = 5;
id = "foundation.companion.lutri-copy-proof";
case = "A cast Lutri copies a controlled instant";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["companion", "copy"];
covers = ["707.10", "603.2"];
state {
  mana A = { colorless: 1, blue: 2, red: 1 };
  card oracle "158a6225-a246-4fd6-aa57-0df8067b4383" as $subject { owner = A; zone = hand; }
  card oracle "4457ed35-7c10-48c8-9776-456485fdf070" as $bolt { owner = A; zone = hand; }
  player B { life = 20; }
}
actions {
  A cast $bolt targeting B hold;
  A cast $subject hold;
  A pass priority; B pass priority;
  A choose for $subject choice 0 = $bolt;
  A pass priority; B pass priority;
  A choose for $subject choice 0 = [];
  A pass priority; B pass priority;
  A pass priority; B pass priority;
}
"#;

#[test]
fn full_pinned_oracle_source_round_trips() {
    let source: CardSource = serde_json::from_str(SOURCE).unwrap();
    let compiled = compile_inputs(
        vec![CardCompilerInput::Oracle(source.clone())],
        &default_ruleset().unwrap(),
    )
    .unwrap();
    let evidence = draft_evidence(&compiled).unwrap();
    let artifact = OracleGrammarCompiler::shared()
        .unwrap()
        .compile_cardpack_artifact(SOURCE, &evidence)
        .unwrap();
    let loaded = load_cardpack(&artifact).unwrap();
    let rendered = RulesTextRenderer::new(&loaded.catalog, ReminderPolicy::None)
        .render_card(loaded.catalog.cards[0].id)
        .plain_text(&loaded.catalog)
        .unwrap();
    let expected = source.oracle_text.unwrap()
        .replace(" (If this card is your chosen companion, you may put it into your hand from outside the game for {3} as a sorcery.)", "")
        .replace("When Lutri enters", "When this creature enters");
    assert_eq!(rendered, expected);
}

fn paired(source: &str, expected: &[&str]) {
    let native = execute_source(source.as_bytes(), "lutri-proof");
    assert_eq!(
        native.code,
        0,
        "{}",
        String::from_utf8_lossy(&native.output)
    );
    let recipient =
        execute_source_with_path(source.as_bytes(), "lutri-proof", ExecutionPath::PlayerView);
    assert_eq!(
        recipient.code,
        0,
        "{}",
        String::from_utf8_lossy(&recipient.output)
    );
    assert_eq!(native.output, recipient.output);
    let observation = String::from_utf8(native.output).unwrap();
    for fact in expected {
        assert!(
            observation.lines().any(|line| line == *fact),
            "missing {fact}: {observation}"
        );
    }
}

#[test]
fn companion_eligibility_and_printed_copy_agree_on_both_boundaries() {
    let expected = include_str!("../../../compliance/cases/foundation/companion/condition-6.check");
    let facts: Vec<_> = expected
        .lines()
        .filter(|line| !line.is_empty() && *line != "legal;")
        .collect();
    paired(COMPANION, &facts);
    paired(COPY, &["B.life = 14;", "stack.objects = [];"]);
}

#[test]
fn a_reanimated_lutri_does_not_copy_a_spell() {
    let state = COPY.split_once("actions {").unwrap().0.replace(
        "  mana A = { colorless: 1, blue: 2, red: 1 };",
        "  mana A = { black: 1, red: 1 };\n  card oracle \"155422a0-a0cd-4399-8ed9-fa68ac2c80a6\" as $necromancer { owner = A; zone = battlefield; controlled_since = before_current_turn; }",
    ).replace(
        "as $subject { owner = A; zone = hand; }",
        "as $subject { owner = A; zone = graveyard; }",
    );
    let source = format!(
        "{state}actions {{\n  A cast $bolt targeting B hold;\n  A activate $necromancer ability printed 1 targeting $subject;\n  A pass priority; B pass priority;\n}}\n"
    );
    paired(
        &source,
        &[
            "B.life = 17;",
            "$subject.zone = battlefield;",
            "stack.objects = [];",
        ],
    );
}
