//! Conditions read the object or game state at the instruction that uses it.
use super::{CasePackCompiler, assert_case};

#[test]
fn count_after_token_creation_uses_the_updated_battlefield() {
    let oracle = serde_json::from_str(include_str!("testdata/token-count.jsonl")).unwrap();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &["Rally for the Throne", "Balduvian Bears"],
        &[oracle],
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/token-count-paid.mtg"),
            include_str!("testdata/token-count-paid.check"),
        ),
        (
            include_str!("testdata/token-count-existing.mtg"),
            include_str!("testdata/token-count-existing.check"),
        ),
        (
            include_str!("testdata/token-count-unpaid.mtg"),
            include_str!("testdata/token-count-unpaid.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, "count after token creation");
    }
}

#[test]
fn active_player_controls_the_middle_instruction_only() {
    let oracle = serde_json::from_str(include_str!("testdata/active-player.jsonl")).unwrap();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &["Rapier Wit", "Balduvian Bears", "Forest"],
        &[oracle],
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/active-player-own.mtg"),
            include_str!("testdata/active-player-own.check"),
        ),
        (
            include_str!("testdata/active-player-other.mtg"),
            include_str!("testdata/active-player-other.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, "active player condition");
    }
}

#[test]
fn cast_timing_changes_both_power_and_toughness_before_the_fight() {
    let oracle = serde_json::from_str(include_str!("testdata/main-fight.jsonl")).unwrap();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &["Tail Swipe", "Balduvian Bears", "Felhide Minotaur"],
        &[oracle],
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/main-fight-own.mtg"),
            include_str!("testdata/main-fight-own.check"),
        ),
        (
            include_str!("testdata/main-fight-other.mtg"),
            include_str!("testdata/main-fight-other.check"),
        ),
    ] {
        assert_case(
            &compiler,
            source,
            expected,
            "fight after a conditional bonus",
        );
    }
}

#[test]
fn single_permanent_condition_observes_type_and_tap_state() {
    let oracle = include_str!("testdata/condition-permanent.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &[
            "Shackle Slinger",
            "Electrostatic Bolt",
            "Ornithopter",
            "Balduvian Bears",
            "Phyrexian Walker",
            "Felhide Minotaur",
        ],
        &oracle,
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/condition-artifact.mtg"),
            include_str!("testdata/condition-artifact.check"),
        ),
        (
            include_str!("testdata/condition-nonartifact.mtg"),
            include_str!("testdata/condition-nonartifact.check"),
        ),
        (
            include_str!("testdata/condition-tapped.mtg"),
            include_str!("testdata/condition-tapped.check"),
        ),
        (
            include_str!("testdata/condition-untapped.mtg"),
            include_str!("testdata/condition-untapped.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, "permanent condition");
    }
}

#[test]
fn no_matching_permanents_is_checked_twice() {
    let oracle = include_str!("testdata/condition-negated.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &[
            "Stenchskipper",
            "Dire Tactics",
            "Goblin Piker",
            "Goblin Surprise",
            "Mountain",
            "Alaborn Trooper",
        ],
        &oracle,
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/negated-absent.mtg"),
            include_str!("testdata/negated-absent.check"),
        ),
        (
            include_str!("testdata/negated-present.mtg"),
            include_str!("testdata/negated-present.check"),
        ),
        (
            include_str!("testdata/negated-late.mtg"),
            include_str!("testdata/negated-late.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, "no matching permanents");
    }
}

#[test]
fn no_matching_permanents_is_checked_after_exile() {
    let oracle = include_str!("testdata/condition-negated.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &[
            "Stenchskipper",
            "Dire Tactics",
            "Goblin Piker",
            "Goblin Surprise",
            "Mountain",
            "Alaborn Trooper",
        ],
        &oracle,
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/negated-exiled.mtg"),
            include_str!("testdata/negated-exiled.check"),
        ),
        (
            include_str!("testdata/negated-survivor.mtg"),
            include_str!("testdata/negated-survivor.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, "no matching permanents");
    }
}

#[test]
fn paid_colors_gate_exile_after_a_legal_target_is_chosen() {
    let oracle = serde_json::from_str(include_str!("testdata/condition-paid.jsonl")).unwrap();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &["Prismatic Ending", "Balduvian Bears"],
        &[oracle],
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/condition-paid-one.mtg"),
            include_str!("testdata/condition-paid-one.check"),
        ),
        (
            include_str!("testdata/condition-paid-two.mtg"),
            include_str!("testdata/condition-paid-two.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, "computed property bound");
    }
}

#[test]
fn damage_history_separates_damage_to_the_recipient_from_life_loss() {
    let oracle = serde_json::from_str(include_str!("testdata/damage-total.jsonl")).unwrap();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &["Final Punishment", "Lightning Bolt", "Soul Feast"],
        &[oracle],
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/damage-total-dealt.mtg"),
            include_str!("testdata/damage-total-dealt.check"),
        ),
        (
            include_str!("testdata/damage-total-loss.mtg"),
            include_str!("testdata/damage-total-loss.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, "turn damage total");
    }
}

#[test]
fn aggregate_objects_reads_only_current_qualifying_permanents() {
    let oracle = include_str!("testdata/aggregate.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &[
            "Torrent of Fire",
            "Fungal Sprouting",
            "Balduvian Bears",
            "Felhide Minotaur",
            "Spined Wurm",
            "Giant Growth",
        ],
        &oracle,
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/aggregate-mana.mtg"),
            include_str!("testdata/aggregate-mana.check"),
        ),
        (
            include_str!("testdata/aggregate-empty.mtg"),
            include_str!("testdata/aggregate-empty.check"),
        ),
        (
            include_str!("testdata/aggregate-growth.mtg"),
            include_str!("testdata/aggregate-growth.check"),
        ),
        (
            include_str!("testdata/aggregate-opposing.mtg"),
            include_str!("testdata/aggregate-opposing.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, "object aggregate");
    }
}

#[test]
fn aggregate_objects_sums_signed_powers_twice_for_an_intervening_condition() {
    let oracle = serde_json::from_str(include_str!("testdata/aggregate-sum.jsonl")).unwrap();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &[
            "Owlbear Shepherd",
            "Balduvian Bears",
            "Spined Wurm",
            "Char-Rumbler",
            "Forest",
            "Mountain",
            "Shock",
        ],
        &[oracle],
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/aggregate-eight.mtg"),
            include_str!("testdata/aggregate-eight.check"),
        ),
        (
            include_str!("testdata/aggregate-negative.mtg"),
            include_str!("testdata/aggregate-negative.check"),
        ),
        (
            include_str!("testdata/aggregate-recheck.mtg"),
            include_str!("testdata/aggregate-recheck.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, "intervening total power");
    }
}

#[test]
fn staged_fight_keeps_both_sources_after_a_conditional_counter() {
    let oracle = serde_json::from_str(include_str!("testdata/staged-fight.jsonl")).unwrap();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &[
            "Duel for Dominance",
            "Craw Wurm",
            "Balduvian Bears",
            "Bog Rats",
            "Pheres-Band Centaurs",
        ],
        &[oracle],
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/staged-fight-coven.mtg"),
            include_str!("testdata/staged-fight-coven.check"),
        ),
        (
            include_str!("testdata/staged-fight-ordinary.mtg"),
            include_str!("testdata/staged-fight-ordinary.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, "fight after a counter");
    }
}

#[test]
fn aggregate_objects_counts_each_nonland_mana_value_once_in_its_own_region() {
    let oracle = include_str!("testdata/aggregate-distinct.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &[
            "Lunar Insight",
            "Sudden Insight",
            "Balduvian Bears",
            "Felhide Minotaur",
            "Spined Wurm",
            "Forest",
        ],
        &oracle,
    )
    .unwrap();
    for source in [
        include_str!("testdata/aggregate-battlefield.mtg"),
        include_str!("testdata/aggregate-graveyard.mtg"),
    ] {
        assert_case(
            &compiler,
            source,
            include_str!("testdata/aggregate-distinct.check"),
            "distinct mana values",
        );
    }
}

#[test]
fn aggregate_objects_uses_signed_extrema_before_applying_any_changes() {
    let oracle = include_str!("testdata/aggregate-comparison.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &[
            "Wretched Banquet",
            "Overwhelming Stampede",
            "Balduvian Bears",
            "Felhide Minotaur",
            "Char-Rumbler",
            "Kraken Hatchling",
            "Spined Wurm",
        ],
        &oracle,
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/aggregate-tie.mtg"),
            include_str!("testdata/aggregate-tie.check"),
        ),
        (
            include_str!("testdata/aggregate-minimum.mtg"),
            include_str!("testdata/aggregate-minimum.check"),
        ),
        (
            include_str!("testdata/aggregate-snapshot.mtg"),
            include_str!("testdata/aggregate-snapshot.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, "object extrema");
    }
}

#[test]
fn name_predicate_selects_cards_in_only_the_requested_graveyards() {
    let oracle = include_str!("testdata/selection-names.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &["Flame Burst", "Galvanic Bombardment", "Spined Wurm"],
        &oracle,
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/selection-names-all.mtg"),
            include_str!("testdata/selection-names-all.check"),
        ),
        (
            include_str!("testdata/selection-names-one.mtg"),
            include_str!("testdata/selection-names-one.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, "card names in graveyards");
    }
}
