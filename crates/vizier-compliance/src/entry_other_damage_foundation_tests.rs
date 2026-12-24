//! Execute the registered source-excluding damage proofs independently of set compilation.
use crate::{
    CaseCategory, CasePackCompiler, ExecutionPath, build_fixture, elaborate_input,
    execute_fixture_with_path, observe, parse_input, serialize_observation,
};

#[test]
fn entry_other_damage_foundations_execute_natively_and_through_recipients() {
    let compiler = CasePackCompiler::new().unwrap();
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/foundation/05-effects"
    ));
    for slug in [
        "entry-other-creature-damage-1",
        "entry-other-creature-damage-3",
        "entry-other-creature-damage-4",
        "entry-other-creature-damage-near-miss",
        "entry-energy-other-damage-pay-one",
        "entry-energy-other-damage-pay-all",
        "entry-energy-other-damage-prior-energy",
        "entry-energy-other-damage-declined",
        "entry-energy-other-damage-source-leaves",
        "entry-energy-other-damage-near-miss",
        "entry-energy-other-damage-reject-zero",
        "entry-energy-other-damage-reject-excess",
    ] {
        let path = root.join(format!("{slug}.mtg"));
        let source = std::fs::read_to_string(&path).unwrap();
        let expected = std::fs::read_to_string(path.with_extension("check")).unwrap();
        assert_case(&compiler, &source, &expected, path.to_str().unwrap());
    }
}

#[test]
fn fixed_entry_other_damage_exemplars_execute_natively_and_through_recipients() {
    let oracle =
        include_str!("../../../fixtures/cards/foundation/entry-other-damage-exemplars.jsonl")
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &[
            "Chaos Maw",
            "Raging Swordtooth",
            "Crater Hellion",
            "Territorial Aetherkite",
            "Staunch Shieldmate",
            "Fervor",
            "Devoted Hero",
            "Dwarven Trader",
            "Aegis Turtle",
            "Ageless Guardian",
            "Cathodion",
            "Mountain",
        ],
        &oracle,
    )
    .unwrap();
    let root = std::path::Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../compliance/cases/sets"
    ));
    for slug in [
        "HOU/chaos-maw",
        "XLN/raging-swordtooth",
        "USG/crater-hellion",
        "DRC/territorial-aetherkite",
    ] {
        let path = root.join(format!("{slug}.mtg"));
        let source = std::fs::read_to_string(&path).unwrap();
        let expected = std::fs::read_to_string(path.with_extension("check")).unwrap();
        assert_case(&compiler, &source, &expected, path.to_str().unwrap());
    }
}

fn assert_case(compiler: &CasePackCompiler, source: &str, expected: &str, slug: &str) {
    let parsed = parse_input(source, slug).unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let mut observations = Vec::new();
    for path in [ExecutionPath::Native, ExecutionPath::PlayerView] {
        let mut input = elaborate_input(parsed.clone(), &pack).unwrap();
        if path == ExecutionPath::Native
            && let Some(header) = input.header.as_mut()
        {
            header
                .tags
                .retain(|tag| tag != "boundary:recipient-root-order");
        }
        let executed =
            execute_fixture_with_path(build_fixture(&input, pack.clone()).unwrap(), &input, path)
                .unwrap_or_else(|error| panic!("{slug} {path:?}: {error:?}"));
        let category = if expected.starts_with("illegal;") {
            CaseCategory::Illegal
        } else {
            CaseCategory::Legal
        };
        assert_eq!(
            executed.report.category, category,
            "{slug} {path:?}: {:?}",
            executed.report
        );
        if category == CaseCategory::Illegal {
            continue;
        }
        assert!(executed.report.replay_checked);
        let text = serialize_observation(&observe(&executed, &input).unwrap()).unwrap();
        for assertion in expected
            .lines()
            .filter(|line| !line.is_empty() && *line != "legal;")
        {
            assert!(
                if let Some(field) = assertion.strip_suffix(" = absent;") {
                    !text
                        .lines()
                        .any(|line| line.starts_with(&format!("{field} = ")))
                } else {
                    text.lines().any(|line| line == assertion)
                },
                "{slug} {path:?}: missing {assertion}\n{text}"
            );
        }
        observations.push(text);
    }
    if observations.len() == 2 {
        assert_eq!(observations[0], observations[1], "{slug}");
    }
}

#[test]
fn damage_and_face_up_triggers_create_tokens_for_their_controller() {
    let oracle = include_str!("testdata/trigger-event-exemplars.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &["Hornet Nest", "Lightning Bolt", "Dog Walker", "Mountain"],
        &oracle,
    )
    .unwrap();
    for (name, source, expected) in [
        (
            "Hornet Nest",
            include_str!("testdata/hornet-nest-damage.mtg"),
            include_str!("testdata/hornet-nest-damage.check"),
        ),
        (
            "Dog Walker",
            include_str!("testdata/dog-walker-turn-up.mtg"),
            include_str!("testdata/dog-walker-turn-up.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, name);
    }
}

#[test]
fn opposing_caster_and_drawer_are_bound_independently_of_the_trigger_controller() {
    let oracle = include_str!("testdata/trigger-event-exemplars.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &[
            "Kambal, Consul of Allocation",
            "Underworld Dreams",
            "Reach Through Mists",
            "Lightning Bolt",
        ],
        &oracle,
    )
    .unwrap();
    assert_case(
        &compiler,
        include_str!("testdata/opponent-casts-and-draws.mtg"),
        include_str!("testdata/opponent-casts-and-draws.check"),
        "Kambal and Underworld Dreams",
    );
}

#[test]
fn death_trigger_opponent_choices_survive_a_checkpoint_between_players() {
    let oracle = include_str!("testdata/trigger-event-exemplars.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &[
            "Elvish Doomsayer",
            "Dictate of Erebos",
            "Dwarven Trader",
            "Lightning Bolt",
        ],
        &oracle,
    )
    .unwrap();
    for (name, source, expected) in [
        (
            "Elvish Doomsayer",
            include_str!("testdata/death-opponent-discard.mtg"),
            include_str!("testdata/death-opponent-discard.check"),
        ),
        (
            "Dictate of Erebos",
            include_str!("testdata/death-opponent-sacrifice.mtg"),
            include_str!("testdata/death-opponent-sacrifice.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, name);
    }
}

#[test]
fn indefinite_control_persists_on_the_selected_permanent_past_cleanup() {
    let oracle = include_str!("testdata/indefinite-control.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &["Invoke the Winds", "Balduvian Bears"],
        &oracle,
    )
    .unwrap();
    assert_case(
        &compiler,
        include_str!("testdata/indefinite-control.mtg"),
        include_str!("testdata/indefinite-control.check"),
        "Invoke the Winds",
    );
}

#[test]
fn next_turn_effect_covers_the_opponents_turn_and_expires_before_the_caster_attacks() {
    let oracle = include_str!("testdata/next-turn-base.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &["Mass Diminish", "Balduvian Bears"],
        &oracle,
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/next-turn-base.mtg"),
            include_str!("testdata/next-turn-base.check"),
        ),
        (
            include_str!("testdata/next-turn-restore.mtg"),
            include_str!("testdata/next-turn-restore.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, "Mass Diminish");
    }
}

#[test]
fn source_control_interval_ends_when_the_source_changes_hands() {
    let oracle = include_str!("testdata/source-control.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &["Mind Flayer", "Ray of Command", "Balduvian Bears"],
        &oracle,
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/source-control.mtg"),
            include_str!("testdata/source-control.check"),
        ),
        (
            include_str!("testdata/source-control-lost.mtg"),
            include_str!("testdata/source-control-lost.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, "Mind Flayer");
    }
}

#[test]
fn source_battlefield_duration_checks_departure_before_and_after_resolution() {
    let oracle = include_str!("testdata/source-present.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &["Sower of Temptation", "Unsummon", "Balduvian Bears"],
        &oracle,
    )
    .unwrap();
    let gone = include_str!("testdata/source-gone.check");
    for (source, expected) in [
        (
            include_str!("testdata/source-present.mtg"),
            include_str!("testdata/source-present.check"),
        ),
        (include_str!("testdata/source-gone-before.mtg"), gone),
        (include_str!("testdata/source-gone-after.mtg"), gone),
    ] {
        assert_case(&compiler, source, expected, "Sower of Temptation");
    }
}

#[test]
fn combat_damage_exiles_a_bounded_prefix_of_the_damaged_players_library() {
    let oracle = include_str!("testdata/library-prefix.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &["Raven Guild Master", "Balduvian Bears"],
        &oracle,
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/library-prefix.mtg"),
            include_str!("testdata/library-prefix.check"),
        ),
        (
            include_str!("testdata/library-short.mtg"),
            include_str!("testdata/library-short.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, "Raven Guild Master");
    }
}

#[test]
fn zone_trigger_player_queries_distinguish_ownership_and_last_known_control() {
    let oracle = include_str!("testdata/observed-controller.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &[
            "Poisonbelly Ogre",
            "Balduvian Bears",
            "Ray of Command",
            "Unsummon",
            "Dingus Staff",
            "Liability",
            "Raise the Alarm",
            "Murder",
        ],
        &oracle,
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/observed-entry.mtg"),
            include_str!("testdata/observed-entry.check"),
        ),
        (
            include_str!("testdata/observed-departed.mtg"),
            include_str!("testdata/observed-departed.check"),
        ),
        (
            include_str!("testdata/observed-death.mtg"),
            include_str!("testdata/observed-death.check"),
        ),
        (
            include_str!("testdata/observed-owner.mtg"),
            include_str!("testdata/observed-owner.check"),
        ),
        (
            include_str!("testdata/observed-token.mtg"),
            include_str!("testdata/observed-token.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, "zone trigger player");
    }
}

#[test]
fn entry_grants_haste_and_power_to_the_same_incarnation() {
    let oracle = include_str!("testdata/entry-haste.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &["In the Web of War", "Balduvian Bears"],
        &oracle,
    )
    .unwrap();
    assert_case(
        &compiler,
        include_str!("testdata/entry-haste.mtg"),
        include_str!("testdata/entry-haste.check"),
        "entry haste",
    );
}

#[test]
fn entry_damage_rechecks_the_exact_creature_at_resolution() {
    let oracle = include_str!("testdata/entry-hit.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &["Aether Flash", "Balduvian Bears", "Unsummon"],
        &oracle,
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/entry-hit.mtg"),
            include_str!("testdata/entry-hit.check"),
        ),
        (
            include_str!("testdata/entry-miss.mtg"),
            include_str!("testdata/entry-miss.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, "entry damage");
    }
}

#[test]
fn attack_trigger_charges_energy_to_the_controller_only_on_payment() {
    let grubs = serde_json::from_str(include_str!("testdata/attack-energy.jsonl")).unwrap();
    let compiler =
        CasePackCompiler::for_named_cards_with_sources(&["Thriving Grubs"], &[grubs]).unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/attack-energy.mtg"),
            include_str!("testdata/attack-energy.check"),
        ),
        (
            include_str!("testdata/attack-decline.mtg"),
            include_str!("testdata/attack-decline.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, "attack energy");
    }
}

#[test]
fn defending_player_and_trigger_controller_survive_removal_from_combat() {
    let oracle = include_str!("testdata/defender.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &["Agate-Blade Assassin", "Unsummon", "Island"],
        &oracle,
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/defender.mtg"),
            include_str!("testdata/defender.check"),
        ),
        (
            include_str!("testdata/defender-departed.mtg"),
            include_str!("testdata/defender-departed.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, "attack defender");
    }
}

#[test]
fn target_player_or_permanent_controller_creates_and_owns_the_token() {
    let oracle = include_str!("testdata/target-player.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &["Acorn Catapult", "Balduvian Bears"],
        &oracle,
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/target-player.mtg"),
            include_str!("testdata/target-player.check"),
        ),
        (
            include_str!("testdata/target-controller.mtg"),
            include_str!("testdata/target-controller.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, "target player or controller");
    }
}

#[test]
fn nontoken_departure_distinguishes_leaving_from_dying() {
    let oracle = include_str!("testdata/leaves-play.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &[
            "Rat King, Pale Piper",
            "Balduvian Bears",
            "Unsummon",
            "Liability",
        ],
        &oracle,
    )
    .unwrap();
    assert_case(
        &compiler,
        include_str!("testdata/leaves-play.mtg"),
        include_str!("testdata/leaves-play.check"),
        "nontoken departure",
    );
}

#[test]
fn entry_player_is_fixed_before_the_entrant_changes_hands() {
    let oracle = include_str!("testdata/entry-player.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &[
            "Polluted Bonds",
            "Forest",
            "Blood Seeker",
            "Ray of Command",
            "Balduvian Bears",
        ],
        &oracle,
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/entry-player.mtg"),
            include_str!("testdata/entry-player.check"),
        ),
        (
            include_str!("testdata/entry-opponent.mtg"),
            include_str!("testdata/entry-opponent.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, "opponent at entry");
    }
}

#[test]
fn player_membership_limits_draws_in_a_three_player_game() {
    let oracle = include_str!("testdata/player-members.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &["Secret Rendezvous", "Words of Wisdom", "Forest"],
        &oracle,
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/player-union.mtg"),
            include_str!("testdata/player-union.check"),
        ),
        (
            include_str!("testdata/player-others.mtg"),
            include_str!("testdata/player-others.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, "players in turn order");
    }
}

#[test]
fn damage_player_and_amount_remain_distinct_from_controller_and_owner() {
    let oracle = include_str!("testdata/damage-player.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &["Hydra Omnivore", "Diviner Spirit", "Forest"],
        &oracle,
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/damage-player-other.mtg"),
            include_str!("testdata/damage-player-other.check"),
        ),
        (
            include_str!("testdata/damage-player-draw.mtg"),
            include_str!("testdata/damage-player-draw.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, "damage player and amount");
    }
}

#[test]
fn observed_damage_sizes_private_discard_for_the_correct_player() {
    let oracle = include_str!("testdata/damage-discard.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &[
            "Needle Specter",
            "Jagged Poppet",
            "Forest",
            "Lightning Bolt",
        ],
        &oracle,
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/damage-discard-hit.mtg"),
            include_str!("testdata/damage-discard-hit.check"),
        ),
        (
            include_str!("testdata/damage-discard-empty.mtg"),
            include_str!("testdata/damage-discard-empty.check"),
        ),
        (
            include_str!("testdata/damage-discard-kept.mtg"),
            include_str!("testdata/damage-discard-kept.check"),
        ),
        (
            include_str!("testdata/damage-discard-received.mtg"),
            include_str!("testdata/damage-discard-received.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, "damage and private discard");
    }
}

#[test]
fn player_loop_counts_are_local_to_the_visited_player() {
    let oracle = include_str!("testdata/player-loop.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &[
            "Stronghold Discipline",
            "Nature's Resurgence",
            "Balduvian Bears",
            "Forest",
        ],
        &oracle,
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/player-loop-life.mtg"),
            include_str!("testdata/player-loop-life.check"),
        ),
        (
            include_str!("testdata/player-loop-draw.mtg"),
            include_str!("testdata/player-loop-draw.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, "individual player counts");
    }
}

#[test]
fn player_fractions_apply_declared_rounding_per_recipient() {
    let oracle = include_str!("testdata/player-fractions.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &[
            "Peer into the Abyss",
            "Heartless Hidetsugu",
            "Dire Fleet Ravager",
            "Forest",
        ],
        &oracle,
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/player-half-draw.mtg"),
            include_str!("testdata/player-half-draw.check"),
        ),
        (
            include_str!("testdata/player-half-damage.mtg"),
            include_str!("testdata/player-half-damage.check"),
        ),
        (
            include_str!("testdata/player-third.mtg"),
            include_str!("testdata/player-third.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, "rounded quantities");
    }
}

#[test]
fn zero_floor_precedes_a_negative_modifier() {
    let oracle = serde_json::from_str(include_str!("testdata/zero-floor.jsonl")).unwrap();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &["Flunk", "Balduvian Bears", "Forest"],
        &[oracle],
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/zero-floor-6.mtg"),
            include_str!("testdata/zero-floor-6.check"),
        ),
        (
            include_str!("testdata/zero-floor-8.mtg"),
            include_str!("testdata/zero-floor-8.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, "hand size and a zero floor");
    }
}

#[test]
fn opponent_count_controls_draw_and_token_quantities() {
    let oracle = include_str!("testdata/opponent-count.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &["Inspired Sphinx", "Tyranid Invasion", "Forest"],
        &oracle,
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/opponent-count-draw.mtg"),
            include_str!("testdata/opponent-count-draw.check"),
        ),
        (
            include_str!("testdata/opponent-count-tokens.mtg"),
            include_str!("testdata/opponent-count-tokens.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, "opponent count");
    }
}

#[test]
fn blocking_and_becoming_blocked_each_trigger_once_per_role_change() {
    let oracle = include_str!("testdata/block-roles.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect::<Vec<_>>();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &["Deepwood Tantiv", "Pride Guardian", "Balduvian Bears"],
        &oracle,
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/block-roles-double.mtg"),
            include_str!("testdata/block-roles-double.check"),
        ),
        (
            include_str!("testdata/block-roles-none.mtg"),
            include_str!("testdata/block-roles-none.check"),
        ),
    ] {
        assert_case(&compiler, source, expected, "combat role changes");
    }
}

#[test]
fn unblocked_attacker_reads_the_defenders_own_graveyard() {
    let oracle = serde_json::from_str(include_str!("testdata/unblocked-defender.jsonl")).unwrap();
    let compiler = CasePackCompiler::for_named_cards_with_sources(
        &["Guiltfeeder", "Ornithopter", "Forest"],
        &[oracle],
    )
    .unwrap();
    for (source, expected) in [
        (
            include_str!("testdata/unblocked-open.mtg"),
            include_str!("testdata/unblocked-open.check"),
        ),
        (
            include_str!("testdata/unblocked-blocked.mtg"),
            include_str!("testdata/unblocked-blocked.check"),
        ),
    ] {
        assert_case(
            &compiler,
            source,
            expected,
            "defender of an unblocked attacker",
        );
    }
}

#[path = "node_condition_foundation_tests.rs"]
mod node_conditions;
