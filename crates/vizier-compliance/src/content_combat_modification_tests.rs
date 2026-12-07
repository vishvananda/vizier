use super::local_card_input;
use crate::parse_input;

#[test]
fn power_based_trample_local_and_oracle_inputs_share_semantics() {
    crate::haste_hexproof_packet_tests::canonical_combat_cases_and_rejected_block_reach_intended_boundary();
    crate::haste_hexproof_packet_tests::canonical_variable_counter_and_unearth_combat_cases_run_through_both_recipients();

    let local_source = r#"
compliance = 3;
id = "test.power_based_trample_equivalence";
case = "local and Oracle power-based trample share semantics";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
definitions {
  card @berserk {
    name = "Generic Power-Based Trample";
    mana_cost = [colored green 1];
    colors = [green];
    types = [instant];
    abilities {
      spell power_based_trample_and_delayed_destroy_if_attacked;
    }
  }
}
state {}
actions {}
"#;
    let input =
        parse_input(local_source, "power-based-trample-local.mtg").expect("parse local input");
    let ruleset = vizier_content_magic::default_ruleset().expect("ruleset");
    let local = local_card_input(&input.definitions[0])
        .expect("local compiler input")
        .compile(&ruleset)
        .expect("compile local input");
    let oracle = crate::oracle_fixture_compiler().compile_json_line(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000186","name":"Generic Power-Based Trample","layout":"normal","mana_cost":"{G}","type_line":"Instant","oracle_text":"Cast this spell only before the combat damage step.\nTarget creature gains trample and gets +X/+0 until end of turn, where X is its power. At the beginning of the next end step, destroy that creature if it attacked this turn.","colors":["G"],"keywords":[]}"#,
        &ruleset,
    )
    .expect("compile Oracle input");

    assert_eq!(
        local.card.casting_restrictions,
        oracle.card.casting_restrictions
    );
    assert_eq!(local.abilities.len(), oracle.abilities.len());
    for (local, oracle) in local.abilities.iter().zip(&oracle.abilities) {
        assert_eq!(local.spec, oracle.spec);
        assert_eq!(local.program, oracle.program);
        assert_eq!(local.continuous_programs, oracle.continuous_programs);
    }
}
