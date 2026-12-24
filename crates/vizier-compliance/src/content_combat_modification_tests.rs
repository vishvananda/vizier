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

    // The local operation stores its window on the card; printed text lowers
    // to a casting condition of the spell.
    assert!(
        local
            .card
            .casting_restrictions
            .contains(&vizier_content_magic::CardCastingRestriction::BeforeCombatDamage)
    );
    let oracle_abilities = oracle
        .abilities
        .iter()
        .filter(|ability| ability.mechanic_id != "casting.condition")
        .collect::<Vec<_>>();
    assert_eq!(oracle_abilities.len() + 1, oracle.abilities.len());
    assert_eq!(local.abilities.len(), oracle_abilities.len());
    for (local, oracle) in local.abilities.iter().zip(oracle_abilities) {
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
        // The independent keyword and power modification apply in layers
        // 6 and 7 respectively, regardless of their order in the sentence.
        let mut remaining = oracle.continuous_programs.clone();
        for program in &local.continuous_programs {
            let index = remaining
                .iter()
                .position(|other| program == other)
                .expect("same contribution");
            remaining.swap_remove(index);
        }
        assert!(remaining.is_empty());
    }
}
