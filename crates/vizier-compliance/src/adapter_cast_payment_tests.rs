//! Canonical incoming casting cases must retain their alternative payments.
use crate::{
    CaseCategory, CasePackCompiler, build_fixture, elaborate_input, execute_fixture, parse_input,
};

const CASES: &[(&str, &str)] = &[
    (
        "madness-optional-cast",
        include_str!("../../../compliance/cases/foundation/02-casting/madness-optional-cast.mtg"),
    ),
    (
        "madness-repeated-casts",
        include_str!("../../../compliance/cases/foundation/02-casting/madness-repeated-casts.mtg"),
    ),
    (
        "weirded-vampire",
        include_str!("../../../compliance/cases/sets/EMN/weirded-vampire.mtg"),
    ),
    (
        "incorrigible-youths",
        include_str!("../../../compliance/cases/sets/SOI/incorrigible-youths.mtg"),
    ),
    (
        "twins-of-maurer-estate",
        include_str!("../../../compliance/cases/sets/SOI/twins-of-maurer-estate.mtg"),
    ),
    (
        "arrogant-wurm",
        include_str!("../../../compliance/cases/sets/TOR/arrogant-wurm.mtg"),
    ),
    (
        "ramosian-greatsword",
        include_str!("../../../compliance/cases/sets/MOM/ramosian-greatsword.mtg"),
    ),
];

#[test]
fn incoming_alternative_casting_cases_keep_their_native_payments() {
    crate::combat_draw_packet_review_tests::morph_and_trample_use_hystrodons_printed_costs_and_damage_trigger();

    crate::snow_hybrid_packet_review_tests::snow_costs_require_enough_snow_mana_and_preserve_intrinsic_flying();
    crate::snow_hybrid_packet_review_tests::hybrid_costs_accept_each_color_and_reject_neither();

    crate::player_view_escalate_tests::expiry_and_exemplars_agree_through_player_view();
    crate::player_view_emerge_tests::canonical_exemplar_agrees_through_player_view();
    crate::hellbent_activation_packet_tests::knight_warp_exiles_at_end_and_normal_cast_stays();

    crate::shadow_shroud_packet_tests::sneak_restricts_time_attacker_payment_and_allows_normal_casting();
    crate::token_improvise_packet_tests::reverse_engineer_and_reactor_improvise_payment_restrictions();

    crate::hybrid_card_packet_tests::flame_javelin_all_payment_branches_keep_four_damage_and_mana_value_six();
    crate::lifelink_card_packet_tests::morph_checks_colored_payment_and_turns_up_at_instant_speed();
    crate::lifelink_card_packet_tests::bidding_creates_exactly_two_tokens_for_the_caster();

    crate::madness_magecraft_speed_packet_tests::madness_card_cases_cover_alternative_costs_damage_and_declining();
    crate::madness_magecraft_speed_packet_tests::greeting_madness_casts_a_sorcery_on_the_opponents_turn();
    crate::flashback_packet_tests::normal_casts_resolve_to_graveyard_before_flashback();
    crate::flashback_packet_tests::flashback_requires_full_alternative_cost_and_cannot_recast_exile(
    );
    crate::flashback_packet_tests::creature_targets_and_graveyard_ownership_are_enforced();
    let mut names = std::collections::BTreeSet::new();
    for (_, source) in CASES {
        names.extend(super::candidate_names(
            &parse_input(source, "case candidates").unwrap(),
        ));
    }
    names.extend(
        [
            "Plains",
            "Island",
            "Swamp",
            "Mountain",
            "Forest",
            "Disrupting Scepter",
            "Twins of Maurer Estate",
            "Darksteel Relic",
        ]
        .map(str::to_owned),
    );
    let names = names.iter().map(String::as_str).collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards(&names).expect("canonical Oracle subset");
    for (name, source) in CASES {
        let parsed = parse_input(source, name).expect("parse canonical case");
        let pack = compiler.compile_fixture(&parsed).expect("compile overlay");
        let input = elaborate_input(parsed, &pack).expect("elaborate case");
        let fixture = build_fixture(&input, pack).expect("build fixture");
        let executed = execute_fixture(fixture, &input).expect("execute canonical case");
        assert_eq!(
            executed.report.category,
            CaseCategory::Legal,
            "{name}: {:?}",
            executed.report
        );
        assert_eq!(
            executed.report.outcomes.len(),
            input.actions.len(),
            "{name}: all actions"
        );
        assert!(executed.report.replay_checked, "{name}: replay");
        let alias = match *name {
            "madness-optional-cast" | "madness-repeated-casts" => "mad",
            "ramosian-greatsword" => "sword",
            _ => "card",
        };
        let lineage = executed.lineages[alias];
        let current = executed
            .fixture
            .engine
            .state()
            .objects()
            .iter()
            .find(|(_, object)| object.provenance.lineage == lineage)
            .map(|(_, object)| object)
            .expect("resolved cast");
        let vizier_magic::state::ObjectRole::Permanent(permanent) = &current.role else {
            panic!("{name}: cast did not resolve onto the battlefield")
        };
        assert_eq!(
            permanent.base_controller, executed.fixture.players["A"],
            "{name}: casting player"
        );
    }
}

#[test]
fn miracle_timing_agrees_through_both_command_boundaries() {
    miracle::paired_proofs();
}

#[test]
fn buyback_cost_cases_agree_through_both_command_boundaries() {
    crate::hybrid_activation_packet_review_tests::locket_costs_reject_underpayment_wrong_color_and_reusing_a_tapped_source();
    crate::assist_extort_packet_review_tests::extort_cards_accept_black_decline_and_ignore_opposing_spells();
    crate::team_pump_packet_tests::buyback_is_optional_costed_and_storm_stacks_without_copying_cards_into_hand();

    crate::bushido_buyback_packet_tests::whispers_buyback_costs_five_and_returns_only_on_resolution(
    );
    macro_rules! case {
        ($path:literal) => {
            (
                $path,
                include_bytes!(concat!("../../../compliance/cases/", $path, ".mtg")).as_slice(),
                u8::from(
                    include_str!(concat!("../../../compliance/cases/", $path, ".check"))
                        .starts_with("illegal;"),
                ),
            )
        };
    }
    let cases = [
        case!("foundation/02-casting/buyback-sacrifice-paid"),
        case!("foundation/02-casting/buyback-sacrifice-unpaid"),
        case!("foundation/02-casting/buyback-mana-paid"),
        case!("foundation/02-casting/buyback-colored-mana-paid"),
        case!("foundation/02-casting/buyback-countered"),
        case!("foundation/02-casting/buyback-all-targets-illegal"),
        case!("foundation/02-casting/buyback-mana-insufficient"),
        case!("foundation/02-casting/buyback-repeat-election"),
        case!("foundation/02-casting/buyback-no-keyword-near-miss"),
        case!("sets/EXO/reaping-the-rewards"),
    ];
    let sources = cases
        .iter()
        .map(|(_, source, _)| *source)
        .collect::<Vec<_>>();
    let mut run = super::fixture_session_for_sources(&sources).expect("canonical Oracle subset");
    for (name, source, code) in cases {
        let native = run(source, name, crate::ExecutionPath::Native);
        assert_eq!(
            native.code,
            code,
            "native {name}: {}",
            String::from_utf8_lossy(&native.output)
        );
        let recipient = run(source, name, crate::ExecutionPath::PlayerView);
        assert_eq!(
            recipient.code,
            code,
            "PlayerView {name}: {}",
            String::from_utf8_lossy(&recipient.output)
        );
        if code == 0 {
            assert_eq!(native.output, recipient.output, "observation {name}");
        } else {
            // Recipient admission may prove the cost unpayable before the
            // native command rejects. Both must produce a rules rejection,
            // never an export/budget coverage fault or a legal observation.
            assert!(!native.output.is_empty(), "native rejection {name}");
            assert!(!recipient.output.is_empty(), "recipient rejection {name}");
        }
    }
}

#[path = "miracle_packet_tests.rs"]
mod miracle;
