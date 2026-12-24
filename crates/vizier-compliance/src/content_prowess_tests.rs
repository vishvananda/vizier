use super::local_card_input;
use crate::parse_input;

pub(super) fn local_prowess_keyword_lowers_to_the_oracle_trigger() {
    let case = r#"
compliance = 3;
id = "test.prowess_equivalence";
case = "local and Oracle prowess share a typed trigger";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
definitions {
  card @subject {
    name = "Generic Prowess Creature";
    types = [creature]; power = 1; toughness = 2;
    abilities { keyword prowess; }
  }
}
state {}
actions {}
"#;
    let parsed = parse_input(case, "prowess.mtg").expect("local prowess fixture");
    let ruleset = vizier_content_magic::default_ruleset().expect("ruleset");
    let local = local_card_input(&parsed.definitions[0])
        .expect("local card")
        .compile(&ruleset)
        .expect("local prowess compiles");
    let oracle = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000a108",
        "name": "Generic Prowess Creature", "layout": "normal",
        "mana_cost":"{0}","type_line": "Creature", "oracle_text": "Prowess",
        "power": "1", "toughness": "2", "keywords": ["Prowess"]
    });
    let oracle = crate::oracle_fixture_compiler()
        .compile_json_line(&oracle.to_string(), &ruleset)
        .expect("Oracle prowess compiles");
    assert_eq!(local.abilities.len(), 1);
    assert_eq!(local.abilities.len(), oracle.abilities.len());
    // Node lowering keeps the pump in the program and emits no effect
    // list; the local card's spec still carries the matcher's.
    let mut expected = local.abilities[0].spec.clone();
    expected.effects.clear();
    expected.duration = None;
    assert_eq!(expected, oracle.abilities[0].spec);
    assert_eq!(local.abilities[0].program, oracle.abilities[0].program);
    assert_eq!(
        local.abilities[0].continuous_programs,
        oracle.abilities[0].continuous_programs
    );
}
