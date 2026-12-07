//! Keep exact authored combinations absent from the pinned Oracle corpus.
//! Public printed controls cover the combat-hit counter event, attack and death
//! venture triggers, opponent target choice, and source-sacrifice damage. The
//! venture original keeps both triggers on one object in the same combat; the
//! split-target original keeps both chooser roles on the activation that
//! sacrifices its own source.

#[test]
fn unprinted_combat_counter_and_effect_combinations_remain_exact() {
    crate::player_view_retained_cost_tests::compare_private_cases(&[
        (
            "foundation.source_combat_counter.larger_counter-original",
            include_bytes!("testdata/foundation-unprinted-combat-effects/larger-counter.mtg").as_slice(),
            include_str!("testdata/foundation-unprinted-combat-effects/larger-counter.check"),
        ),
        (
            "foundation.source_combat_counter.unequal_counter-original",
            include_bytes!("testdata/foundation-unprinted-combat-effects/unequal-counter.mtg").as_slice(),
            include_str!("testdata/foundation-unprinted-combat-effects/unequal-counter.check"),
        ),
        (
            "foundation.effects.venture_attack_death-original",
            include_bytes!("testdata/foundation-unprinted-combat-effects/venture-attack-death.mtg").as_slice(),
            include_str!("testdata/foundation-unprinted-combat-effects/venture-attack-death.check"),
        ),
        (
            "foundation.effects.source_sacrifice_opponent_chosen_target-original",
            include_bytes!(
                "testdata/foundation-unprinted-combat-effects/source-sacrifice-opponent-chosen-target.mtg"
            )
            .as_slice(),
            include_str!(
                "testdata/foundation-unprinted-combat-effects/source-sacrifice-opponent-chosen-target.check"
            ),
        ),
    ]);
}
