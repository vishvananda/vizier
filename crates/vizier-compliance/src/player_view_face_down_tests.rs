//! Canonical face-down procedures use both production command boundaries.
use crate::player_view_retained_cost_tests::compare_cases;

/// Composes the existing face-down cost, flying and captured-damage owners.
/// Both command boundaries must agree through casting, morph and resolution,
/// including the foundation's rejected morph action and ground blocker.
fn assert_morph_damage_life_gain_recipient_agreement() {
    compare_cases(&[
        ("sets/ONS/exalted-angel", 0),
        ("foundation/02-casting/morph_face_down", 0),
        ("foundation/02-casting/morph_generic_turn_up", 0),
        ("foundation/02-casting/morph_near_miss", 1),
        ("foundation/03-combat/flying-blocks-flying", 0),
        ("foundation/03-combat/flying-rejects-ground-blocker", 1),
        ("foundation/05-effects/source-damage-triggers-life-gain", 0),
    ]);
}

#[test]
fn disguise_face_down_and_turn_up_agree_through_player_view() {
    crate::player_view_cloak_tests::assert_cloak_recipient_contract();
    compare_cases(&[
        ("foundation/02-casting/disguise-blue-turn-up", 0),
        ("foundation/02-casting/disguise-face-down", 0),
        ("foundation/02-casting/disguise-face-up-no-ward", 0),
        ("foundation/02-casting/disguise-generic-turn-up", 0),
        ("foundation/02-casting/disguise-hybrid-green-turn-up", 0),
        ("foundation/02-casting/disguise-hybrid-red-turn-up", 0),
        ("foundation/02-casting/disguise-no-ability-near-miss", 1),
        ("foundation/02-casting/disguise-own-spell-no-ward", 0),
        ("foundation/02-casting/disguise-underpayment", 1),
    ]);
}

#[test]
fn disguise_ward_procedures_agree_through_player_view() {
    compare_cases(&[
        ("foundation/02-casting/disguise-ward-declined", 0),
        ("foundation/02-casting/disguise-ward-paid", 0),
        ("sets/MKM/bolrac-clan-basher", 0),
        ("sets/MKM/defenestrated-phantom", 0),
        ("sets/MKM/riftburst-hellion", 0),
    ]);
}

#[test]
fn manifest_procedures_agree_through_player_view() {
    compare_cases(&[
        ("foundation/05-effects/manifest-creature-turn-up", 0),
        ("foundation/05-effects/manifest-hand", 0),
        ("foundation/05-effects/manifest-library-one", 0),
        ("foundation/05-effects/manifest-library-two", 0),
        ("foundation/05-effects/manifest-near-miss-draw", 0),
        (
            "foundation/05-effects/manifest-noncreature-cannot-turn-up",
            1,
        ),
        ("foundation/05-effects/manifest-source-dies", 0),
        ("sets/C19/scroll-of-fate", 0),
        ("sets/FRF/ethereal-ambush", 0),
        ("sets/FRF/soul-summons", 0),
        ("sets/FRF/sultai-emissary", 0),
    ]);
}

#[test]
fn foretell_procedures_agree_through_player_view() {
    compare_cases(&[
        ("foundation/02-casting/foretell-colored-cost", 0),
        ("foundation/02-casting/foretell-near-miss", 1),
        ("foundation/02-casting/foretell-same-turn-rejected", 1),
        ("foundation/02-casting/foretell-zero-cost", 0),
        ("sets/KHM/augury-raven", 0),
        ("sets/KHM/demon-bolt", 0),
        ("sets/KHM/gods-hall-guardian", 0),
        ("sets/KHM/saw-it-coming", 0),
        ("sets/KHM/scorn-effigy", 0),
    ]);
}

#[path = "player_view_face_down_root_tests.rs"]
pub(crate) mod roots;

#[test]
fn megamorph_costs_and_atomic_counter_agree_through_player_view() {
    assert_morph_damage_life_gain_recipient_agreement();
    crate::flying_keyword_packet_tests::five_morph_and_megamorph_cards_agree_through_player_view();
    crate::flying_keyword_packet_tests::megamorph_requires_exact_mana_and_colored_pips();
    crate::flying_keyword_packet_tests::morph_requires_exact_mana_and_uses_the_printed_turn_up_color();
    crate::megamorph_equipment_packet_tests::megamorph_requires_three_to_cast_and_the_exact_colored_turn_up_cost();
    compare_cases(&[
        ("foundation/02-casting/megamorph-black-turn-up", 0),
        ("foundation/02-casting/megamorph-blue-turn-up", 0),
        ("foundation/02-casting/megamorph-cast-underpayment", 1),
        (
            "foundation/02-casting/megamorph-counter-before-state-based-actions",
            0,
        ),
        ("foundation/02-casting/megamorph-face-down", 0),
        ("foundation/02-casting/megamorph-face-up-near-miss", 1),
        ("foundation/02-casting/megamorph-green-turn-up", 0),
        (
            "foundation/02-casting/megamorph-instant-speed-special-action",
            0,
        ),
        (
            "foundation/02-casting/megamorph-ordinary-morph-near-miss",
            0,
        ),
        ("foundation/02-casting/megamorph-underpayment", 1),
        ("foundation/02-casting/megamorph-white-turn-up", 0),
    ]);
}

#[test]
fn hypothetical_megamorph_costs_and_intrinsic_zero_toughness_agree() {
    let compiler = crate::CasePackCompiler::for_named_cards(&[]).unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/megamorph-generic-turn-up.mtg"),
            include_str!("testdata/megamorph-generic-turn-up.check"),
        ),
        (
            include_str!("testdata/megamorph-hybrid-green-turn-up.mtg"),
            include_str!("testdata/megamorph-hybrid-green-turn-up.check"),
        ),
        (
            include_str!("testdata/megamorph-hybrid-red-turn-up.mtg"),
            include_str!("testdata/megamorph-hybrid-red-turn-up.check"),
        ),
        (
            include_str!("testdata/megamorph-variable-turn-up.mtg"),
            include_str!("testdata/megamorph-variable-turn-up.check"),
        ),
        (
            include_str!("testdata/megamorph-zero-turn-up.mtg"),
            include_str!("testdata/megamorph-zero-turn-up.check"),
        ),
        (
            include_str!("testdata/megamorph-counter-before-state-based-actions-original.mtg"),
            include_str!("testdata/megamorph-counter-before-state-based-actions-original.check"),
        ),
    ] {
        crate::commander_foundation_tests::run_using(&compiler, source, expected);
    }
}

#[test]
fn hypothetical_disguise_zero_turns_face_up_without_mana() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[(
        "disguise-zero-turn-up",
        include_bytes!("testdata/disguise-zero-turn-up.mtg"),
        include_str!("testdata/disguise-zero-turn-up.check"),
    )]);
}
