//! Canonical stack procedures use the same Native and recipient boundaries.
use crate::player_view_retained_cost_tests::compare_cases;

#[test]
fn cascade_exile_choices_agree_through_player_view() {
    crate::team_pump_packet_tests::cascade_can_be_declined_without_casting_its_hit();

    crate::discover_foundation_tests::generic_discover_proofs_execute_and_match_their_observations(
    );
    crate::discover_foundation_tests::discover_proofs_agree_through_player_view();
    compare_cases(&[
        ("foundation/02-casting/cascade-casts-lesser-nonland", 0),
        ("foundation/02-casting/cascade-chained-casts", 0),
        ("foundation/02-casting/cascade-countered-source", 0),
        ("foundation/02-casting/cascade-declines-cast", 0),
        ("foundation/02-casting/cascade-multiple-instances", 0),
        ("foundation/02-casting/cascade-noncreature-spell", 0),
        ("foundation/02-casting/cascade-empty-library", 0),
        ("foundation/02-casting/cascade-entered-not-cast", 0),
        ("foundation/02-casting/cascade-no-hit", 0),
        ("foundation/02-casting/cascade-no-keyword-near-miss", 0),
        ("foundation/02-casting/cascade-uncastable-hit", 0),
        ("sets/ARB/bloodbraid-elf", 0),
        ("sets/ARB/enlisted-wurm", 0),
        ("sets/CMR/maelstrom-colossus", 0),
        ("sets/PC2/shardless-agent", 0),
    ]);
}

#[test]
fn unearth_delayed_exile_agrees_through_player_view() {
    crate::embalm_color_packet_tests::embalmed_cards_have_no_mana_cost_and_preserve_their_abilities(
    );
    crate::embalm_color_packet_tests::embalm_and_blocking_rejections_through_both_paths();
    crate::player_view_aftermath_tests::aftermath_cases_agree_through_player_view();
    crate::player_view_aftermath_tests::aftermath_near_misses_are_rules_rejections_through_player_view();
    crate::player_view_aftermath_tests::graveyard_face_and_payment_rebuild_from_both_recipients();
    crate::player_view_retrace_tests::retrace_foundations_and_exemplars_agree_through_player_view();
    crate::player_view_retrace_tests::retrace_refusals_are_rules_rejections_through_player_view();
    crate::player_view_soulbond_tests::assert_pairing_cases();
    compare_cases(&[
        ("foundation/05-effects/unearth-end-step", 0),
        ("foundation/05-effects/unearth-departure", 0),
        ("foundation/05-effects/unearth-haste", 0),
        ("foundation/05-effects/unearth-near-miss", 1),
        ("sets/ALA/dregscape-zombie", 0),
        ("sets/ALA/kathari-screecher", 0),
    ]);
}

#[path = "player_view_stack_root_tests.rs"]
mod roots;

#[test]
fn zero_cost_zombie_copy_cases_agree_through_player_view() {
    crate::embalm_color_packet_tests::zero_cost_zombie_copy_cases_agree_through_player_view();
}

#[test]
fn hypothetical_name_changes_preserve_exact_artisans_targeting_facts() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "literal Goblin Artisans name excludes a pending target",
            include_bytes!("testdata/random-counter-excludes-literal-creature-name-original.mtg"),
            include_str!("testdata/random-counter-excludes-literal-creature-name-original.check"),
        ),
        (
            "shared non-Artisans name still allows both activations",
            include_bytes!("testdata/random-counter-ignores-current-creature-name-original.mtg"),
            include_str!("testdata/random-counter-ignores-current-creature-name-original.check"),
        ),
    ]);
}
