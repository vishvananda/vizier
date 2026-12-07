#[path = "oracle_aura_test_runner.rs"]
mod runner;

fn verify(source: &str, expected: &str) {
    let result = runner::execute(source);
    let output = String::from_utf8_lossy(&result.output);
    if expected.starts_with("illegal;") {
        assert_eq!(result.code, 1, "{output}");
    } else {
        assert_eq!(result.code, 0, "{output}");
        for fact in expected.lines().skip(1).filter(|line| !line.is_empty()) {
            assert!(output.contains(fact), "missing {fact}: {output}");
        }
    }
}
fn attached_coven_exile_cost() {
    verify(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-coven-exile-cost.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-coven-exile-cost.check"
        ),
    );
}
fn distinct_power_activation_rejects_duplicates() {
    verify(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/distinct-power-activation-rejects-duplicates.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/distinct-power-activation-rejects-duplicates.check"
        ),
    );
}
fn opponent_sorcery_destroys_aura() {
    verify(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/opponent-sorcery-destroys-aura.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/opponent-sorcery-destroys-aura.check"
        ),
    );
}
fn opponent_activation_rejects_controller() {
    verify(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/opponent-activation-rejects-controller.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/opponent-activation-rejects-controller.check"
        ),
    );
}
fn attached_typed_discard_untap() {
    verify(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-typed-discard-untap.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-typed-discard-untap.check"
        ),
    );
}
fn typed_discard_rejects_duplicate_card() {
    verify(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/typed-discard-rejects-duplicate-card.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/typed-discard-rejects-duplicate-card.check"
        ),
    );
}
fn attached_clue_sacrifice_draw() {
    verify(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-clue-sacrifice-draw.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-clue-sacrifice-draw.check"
        ),
    );
}
fn split_second_rejects_spell() {
    verify(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/split-second-rejects-spell.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/split-second-rejects-spell.check"
        ),
    );
}
fn attached_defender_rejects_attack() {
    verify(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-defender-rejects-attack.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-defender-rejects-attack.check"
        ),
    );
}
fn attached_combat_prevention_blocker() {
    verify(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-combat-prevention-blocker.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-combat-prevention-blocker.check"
        ),
    );
}
fn attached_exile_ignores_departed_incarnation() {
    verify(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-exile-ignores-departed-incarnation.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-exile-ignores-departed-incarnation.check"
        ),
    );
}
fn attached_lock_rejects_activation() {
    verify(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-lock-rejects-activation.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-lock-rejects-activation.check"
        ),
    );
}
fn nonland_enchant_rejects_artifact_land() {
    verify(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/nonland-enchant-rejects-artifact-land.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/nonland-enchant-rejects-artifact-land.check"
        ),
    );
}
fn attached_lock_rejects_block() {
    verify(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-lock-rejects-block.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-lock-rejects-block.check"
        ),
    );
}
fn typed_discard_rejects_wrong_type() {
    verify(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/typed-discard-rejects-wrong-type.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/typed-discard-rejects-wrong-type.check"
        ),
    );
}
fn permanent_entry_taps_land() {
    verify(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/permanent-entry-taps-land.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/permanent-entry-taps-land.check"
        ),
    );
}
fn attached_clue_characteristics() {
    verify(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-clue-characteristics.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-clue-characteristics.check"
        ),
    );
}
fn split_second_rejects_nonmana_activation() {
    verify(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/split-second-rejects-nonmana-activation.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/split-second-rejects-nonmana-activation.check"
        ),
    );
}
fn split_second_allows_mana_activation() {
    verify(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/split-second-allows-mana-activation.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/split-second-allows-mana-activation.check"
        ),
    );
}
fn attached_permanent_skips_untap_step() {
    verify(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-permanent-skips-untap-step.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-permanent-skips-untap-step.check"
        ),
    );
}
fn opponent_activation_rejects_wrong_turn() {
    verify(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/opponent-activation-rejects-wrong-turn.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/opponent-activation-rejects-wrong-turn.check"
        ),
    );
}
fn attached_lock_rejects_attack() {
    verify(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-lock-rejects-attack.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-lock-rejects-attack.check"
        ),
    );
}
fn attached_transformation_removes_printed_activation() {
    verify(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-transformation-removes-printed-activation.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-transformation-removes-printed-activation.check"
        ),
    );
}
fn split_second_ends_on_resolution() {
    verify(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/split-second-ends-on-resolution.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/split-second-ends-on-resolution.check"
        ),
    );
}
fn attached_clue_transforms_planeswalker() {
    verify(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-clue-transforms-planeswalker.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-clue-transforms-planeswalker.check"
        ),
    );
}
fn attached_clue_enchants_noncreature_clue() {
    verify(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-clue-enchants-noncreature-clue.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/attached-clue-enchants-noncreature-clue.check"
        ),
    );
}
fn typed_discard_repeated_activation() {
    verify(
        include_str!(
            "../../../compliance/cases/foundation/05-effects/typed-discard-repeated-activation.mtg"
        ),
        include_str!(
            "../../../compliance/cases/foundation/05-effects/typed-discard-repeated-activation.check"
        ),
    );
}

pub(crate) fn assert_packet_contracts() {
    attached_coven_exile_cost();
    distinct_power_activation_rejects_duplicates();
    opponent_sorcery_destroys_aura();
    opponent_activation_rejects_controller();
    attached_typed_discard_untap();
    typed_discard_rejects_duplicate_card();
    attached_clue_sacrifice_draw();
    split_second_rejects_spell();
    attached_defender_rejects_attack();
    attached_combat_prevention_blocker();
    attached_exile_ignores_departed_incarnation();
    attached_lock_rejects_activation();
    nonland_enchant_rejects_artifact_land();
    attached_lock_rejects_block();
    typed_discard_rejects_wrong_type();
    permanent_entry_taps_land();
    attached_clue_characteristics();
    split_second_rejects_nonmana_activation();
    split_second_allows_mana_activation();
    attached_permanent_skips_untap_step();
    opponent_activation_rejects_wrong_turn();
    attached_lock_rejects_attack();
    attached_transformation_removes_printed_activation();
    split_second_ends_on_resolution();
    attached_clue_transforms_planeswalker();
    attached_clue_enchants_noncreature_clue();
    typed_discard_repeated_activation();
}

// The printed Candletrap fixture covers the same Coven restriction. This
// hypothetical mana ability additionally proves a green mana can be spent.
#[test]
fn coven_mana_activation_and_consumption_agree_through_both_recipients() {
    let source = include_bytes!("testdata/coven-mana-activation.mtg");
    let check = include_str!("testdata/coven-mana-activation.check");
    let mut run = crate::adapter::fixture_session_for_sources(&[source.as_slice()]).unwrap();
    let native = run(
        source,
        "coven-mana-activation",
        crate::ExecutionPath::Native,
    );
    let recipient = run(
        source,
        "coven-mana-activation",
        crate::ExecutionPath::PlayerView,
    );
    let output = String::from_utf8(native.output).unwrap();
    assert_eq!(native.code, 0, "{output}");
    assert_eq!(recipient.code, 0, "{:?}", recipient.output);
    assert_eq!(output.as_bytes(), recipient.output.as_slice());
    for fact in check.lines().filter(|line| !line.is_empty()) {
        assert!(
            output.lines().any(|line| line == fact),
            "missing {fact}\n{output}"
        );
    }
}
