use crate::{
    CaseCategory, build_fixture, compile_fixture_pack, elaborate_input, execute_fixture,
    parse_input,
};
use vizier_magic::state::{RegionScope, ZoneKind};

pub(super) fn ordered_targeted_triggers_retain_each_decision() {
    resolution_payment_refusal_retains_death_trigger_target();
    resolution_payment_refusal_requires_trigger_target_response();
    let parsed = parse_input(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/soulshift-multiple-instances.mtg"
        ),
        "ordered-targeted-triggers.mtg",
    )
    .expect("parse");
    let pack = compile_fixture_pack(&parsed).expect("pack");
    let input = elaborate_input(parsed, &pack).expect("elaborate");
    let result =
        execute_fixture(build_fixture(&input, pack).expect("fixture"), &input).expect("execute");
    assert_eq!(
        result.report.category,
        CaseCategory::Legal,
        "{:?}",
        result.report
    );
    assert!(result.report.replay_checked);
    let player = result.fixture.players["A"];
    let hand = result
        .fixture
        .engine
        .state()
        .active_instance()
        .regions
        .iter()
        .find_map(|(_, region)| {
            (region.kind == ZoneKind::Hand && region.scope == RegionScope::Player(player))
                .then_some(region)
        })
        .expect("controller's hand");
    assert_eq!(
        hand.loose_objects.len(),
        2,
        "each instance returns its target"
    );
}

fn resolution_payment_refusal_retains_death_trigger_target() {
    let source = include_str!(
        "../../../compliance/cases/foundation/07-turn/resolution-payment-refusal-retains-death-trigger-target.mtg"
    );
    let parsed = parse_input(source, "resolution-payment-trigger.mtg").expect("parse");
    let compiler = crate::CasePackCompiler::for_named_cards(&[]).expect("compiler");
    let pack = compiler.compile_fixture(&parsed).expect("pack");
    let input = elaborate_input(parsed, &pack).expect("elaborate");
    let result =
        execute_fixture(build_fixture(&input, pack).expect("fixture"), &input).expect("execute");
    assert_eq!(
        result.report.category,
        CaseCategory::Legal,
        "{:?}",
        result.report
    );
    assert!(result.report.replay_checked);
    let player = result.fixture.players["B"];
    let hand = result
        .fixture
        .engine
        .state()
        .active_instance()
        .regions
        .iter()
        .find_map(|(_, region)| {
            (region.kind == ZoneKind::Hand && region.scope == RegionScope::Player(player))
                .then_some(region)
        })
        .expect("controller's hand");
    assert_eq!(
        hand.loose_objects.len(),
        1,
        "the death trigger returns its target"
    );
}

fn resolution_payment_refusal_requires_trigger_target_response() {
    let source = include_str!(
        "../../../compliance/cases/foundation/07-turn/resolution-payment-refusal-retains-death-trigger-target.mtg"
    );
    let source = source.replace(
        "B choose for $source choice 0 = $target;",
        "B pass priority;",
    );
    let parsed = parse_input(&source, "missing-payment-trigger-target.mtg").expect("parse");
    let compiler = crate::CasePackCompiler::for_named_cards(&[]).expect("compiler");
    let pack = compiler.compile_fixture(&parsed).expect("pack");
    let input = elaborate_input(parsed, &pack).expect("elaborate");
    let error = match execute_fixture(build_fixture(&input, pack).expect("fixture"), &input) {
        Ok(result) => panic!("missing target response was accepted: {:?}", result.report),
        Err(error) => error,
    };
    assert_eq!(
        error.to_string(),
        "committed command opened targets with no following choice action"
    );
}

#[test]
fn hypothetical_soulshift_zero_and_self_return_agree_through_both_recipients() {
    let cases: [(&str, &[u8], &str); 2] = [
        (
            "soulshift-zero",
            include_bytes!("testdata/soulshift-zero.mtg"),
            include_str!("testdata/soulshift-zero.check"),
        ),
        (
            "soulshift-returns-itself",
            include_bytes!("testdata/soulshift-returns-itself.mtg"),
            include_str!("testdata/soulshift-returns-itself.check"),
        ),
    ];
    assert_paired_fixture_checks(cases);
}

#[test]
fn hypothetical_support_zero_and_artifact_only_agree_through_both_recipients() {
    assert_paired_fixture_checks([
        (
            "support-printed-zero",
            include_bytes!("testdata/support-printed-zero.mtg"),
            include_str!("testdata/support-printed-zero.check"),
        ),
        (
            "support-artifact-only",
            include_bytes!("testdata/support-artifact-only.mtg"),
            include_str!("testdata/support-artifact-only.check"),
        ),
    ]);
}

#[test]
fn unlabelled_ally_tap_cost_agrees_through_both_recipients() {
    assert_paired_fixture_checks([(
        "cohort-unlabelled",
        include_bytes!("testdata/cohort-unlabelled.mtg"),
        include_str!("testdata/cohort-unlabelled.check"),
    )]);
}

#[test]
fn hypothetical_explicit_colorless_licid_end_agrees_through_both_recipients() {
    assert_paired_fixture_checks([(
        "licid-form-colorless",
        include_bytes!("testdata/licid-form-colorless.mtg"),
        include_str!("testdata/licid-form-colorless.check"),
    )]);
}

#[test]
fn hypothetical_single_upkeep_triggers_preserve_life_loss_and_surveil() {
    assert_paired_fixture_checks([
        (
            "upkeep-life-loss-twelve",
            include_bytes!("testdata/upkeep-life-loss-twelve.mtg"),
            include_str!("testdata/upkeep-life-loss-twelve.check"),
        ),
        (
            "upkeep-surveil-three-split",
            include_bytes!("testdata/upkeep-surveil-three-split.mtg"),
            include_str!("testdata/upkeep-surveil-three-split.check"),
        ),
    ]);
}

#[test]
fn hypothetical_mandatory_entry_fight_preserves_reciprocal_damage() {
    assert_paired_fixture_checks([(
        "fight-mandatory-entry",
        include_bytes!("testdata/fight-mandatory-entry.mtg"),
        include_str!("testdata/fight-mandatory-entry.check"),
    )]);
}

#[test]
fn hypothetical_constellation_checks_the_source_entry_independently() {
    assert_paired_fixture_checks([(
        "constellation-non-enchantment-source",
        include_bytes!("testdata/constellation-non-enchantment-source.mtg"),
        include_str!("testdata/constellation-non-enchantment-source.check"),
    )]);
}

#[test]
fn hypothetical_generic_multikicker_counts_paid_instances() {
    assert_paired_fixture_checks([
        (
            "multikicker-generic-once",
            include_bytes!("testdata/multikicker-generic-once.mtg"),
            include_str!("testdata/multikicker-generic-once.check"),
        ),
        (
            "multikicker-generic-repeat",
            include_bytes!("testdata/multikicker-generic-repeat.mtg"),
            include_str!("testdata/multikicker-generic-repeat.check"),
        ),
        (
            "multikicker-missing-keyword",
            include_bytes!("testdata/multikicker-missing-keyword.mtg"),
            include_str!("testdata/multikicker-missing-keyword.check"),
        ),
    ]);
}

#[test]
fn hypothetical_colored_escalate_charges_each_extra_mode() {
    assert_paired_fixture_checks([(
        "escalate-colored-paid",
        include_bytes!("testdata/escalate-colored-paid.mtg"),
        include_str!("testdata/escalate-colored-paid.check"),
    )]);
}

#[test]
fn hypothetical_multiple_for_mirrodin_triggers_create_and_equip_rebels() {
    assert_paired_fixture_checks([(
        "for-mirrodin-multiple",
        include_bytes!("testdata/for-mirrodin-multiple.mtg"),
        include_str!("testdata/for-mirrodin-multiple.check"),
    )]);
}

#[test]
fn hypothetical_bare_attachment_keywords_preserve_creation_and_cleanup() {
    assert_paired_fixture_checks([
        (
            "for-mirrodin-bare-keyword",
            include_bytes!("testdata/for-mirrodin-bare-keyword-original.mtg"),
            include_str!("testdata/for-mirrodin-bare-keyword-original.check"),
        ),
        (
            "living-weapon-zero-toughness",
            include_bytes!("testdata/living-weapon-zero-toughness-original.mtg"),
            include_str!("testdata/living-weapon-zero-toughness-original.check"),
        ),
    ]);
}

#[test]
fn hypothetical_vivid_with_no_colored_permanents_has_zero_power() {
    assert_paired_fixture_checks([(
        "vivid-zero-colors",
        include_bytes!("testdata/vivid-zero-colors-original.mtg"),
        include_str!("testdata/vivid-zero-colors-original.check"),
    )]);
}

#[test]
fn hypothetical_artifact_planeswalker_leaves_and_returns_to_its_owner() {
    assert_paired_fixture_checks([(
        "citizens-arrest-artifact-planeswalker-original",
        include_bytes!("testdata/citizens-arrest-artifact-planeswalker-original.mtg"),
        include_str!("testdata/citizens-arrest-artifact-planeswalker-original.check"),
    )]);
}

#[test]
fn hypothetical_numberless_and_zero_vanishing_still_survive() {
    assert_paired_fixture_checks([(
        "vanishing-numberless-and-zero-original",
        include_bytes!("testdata/vanishing-numberless-and-zero-original.mtg"),
        include_str!("testdata/vanishing-numberless-and-zero-original.check"),
    )]);
}

#[test]
fn hypothetical_paired_riders_do_not_supply_a_missing_soulbond_ability() {
    assert_paired_fixture_checks([
        (
            "soulbond-no-keyword-original",
            include_bytes!("testdata/soulbond-no-keyword-original.mtg"),
            include_str!("testdata/soulbond-no-keyword-original.check"),
        ),
        (
            "soulbond-copy-without-keyword-original",
            include_bytes!("testdata/soulbond-copy-without-keyword-original.mtg"),
            include_str!("testdata/soulbond-copy-without-keyword-original.check"),
        ),
    ]);
}

#[test]
fn hypothetical_song_removes_both_layers_from_the_same_source() {
    assert_paired_fixture_checks([(
        "song-of-the-dryads-layer-composition-original",
        include_bytes!("testdata/song-of-the-dryads-layer-composition-original.mtg"),
        include_str!("testdata/song-of-the-dryads-layer-composition-original.check"),
    )]);
}

#[test]
fn back_to_nature_checks_enchantment_on_the_hypothetical_artifact_hybrid() {
    assert_paired_fixture_checks([(
        "back-to-nature-hybrid-original",
        include_bytes!("testdata/back-to-nature-hybrid-original.mtg"),
        include_str!("testdata/back-to-nature-hybrid-original.check"),
    )]);
}

#[test]
fn hypothetical_mirran_safehouse_retains_self_tap_and_untap_grants() {
    assert_paired_fixture_checks([(
        "mirran-safehouse-self-state-original",
        include_bytes!("testdata/mirran-safehouse-self-state-original.mtg"),
        include_str!("testdata/mirran-safehouse-self-state-original.check"),
    )]);
}

#[test]
fn hypothetical_reality_twist_retains_amount_and_ignores_nontap_land_mana() {
    assert_paired_fixture_checks([(
        "reality-twist-amount-and-nontap-original",
        include_bytes!("testdata/reality-twist-amount-and-nontap-original.mtg"),
        include_str!("testdata/reality-twist-amount-and-nontap-original.check"),
    )]);
}

fn assert_paired_fixture_checks<const N: usize>(cases: [(&str, &[u8], &str); N]) {
    crate::player_view_retained_cost_tests::compare_private_cases(&cases);
}
