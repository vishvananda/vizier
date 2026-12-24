use super::local_card_input;
use crate::parse_input;

#[test]
fn life_paid_mana_local_and_oracle_inputs_share_semantics() {
    let local_source = r#"
compliance = 3;
id = "test.life_paid_mana_equivalence";
case = "local and Oracle life-paid mana permissions share semantics";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
definitions {
  card @permission {
    name = "Generic Life-Paid Mana Permission";
    mana_cost = [colored green 2];
    colors = [green];
    types = [sorcery];
    abilities { spell create_life_paid_colorless_mana_permission; }
  }
}
state {}
actions {}
"#;
    let input = parse_input(local_source, "life-paid-mana-local.mtg").expect("parse local input");
    let ruleset = vizier_content_magic::default_ruleset().expect("ruleset");
    let local = local_card_input(&input.definitions[0])
        .expect("local compiler input")
        .compile(&ruleset)
        .expect("compile local input");
    let oracle = crate::oracle_fixture_compiler().compile_json_line(
        r#"{"oracle_id":"d1b815d1-2848-40d4-a555-66822d1becbc","name":"Channel","layout":"normal","mana_cost":"{G}{G}","type_line":"Sorcery","oracle_text":"Until end of turn, any time you could activate a mana ability, you may pay 1 life. If you do, add {C}.","keywords":[],"produced_mana":["C"],"colors":["G"]}"#,
        &ruleset,
    )
    .expect("compile Oracle input");

    assert_eq!(local.abilities.len(), oracle.abilities.len());
    for (local, oracle) in local.abilities.iter().zip(&oracle.abilities) {
        // Effect specs are compiler-side input to the legacy lowering; node
        // lowering carries those effects in its programs instead. Compare the
        // remaining spell contract as well as the complete executable programs.
        let mut local_frame = local.spec.clone();
        let mut oracle_frame = oracle.spec.clone();
        local_frame.effects.clear();
        oracle_frame.effects.clear();
        local_frame.duration = None;
        oracle_frame.duration = None;
        assert_eq!(local_frame, oracle_frame);
        assert_eq!(local.program, oracle.program);
        assert_eq!(local.continuous_programs, oracle.continuous_programs);
    }
}
