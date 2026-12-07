use super::*;
use crate::game::semantic_setup::SemanticSetup;
use crate::state::{
    DamageState, MagicEventKind, ObjectRole, PermanentState, RegionPlacement, ZoneChangeRequest,
};
use vizier_core::ObjectId;

const TYPE_EVASIVE: &str = "00000000-0000-4000-8000-000000000280";
const SUBTYPE_WALKER: &str = "00000000-0000-4000-8000-000000000281";
const ARTIFACT_CREATURE: &str = "00000000-0000-4000-8000-000000000282";
const DESERT: &str = "00000000-0000-4000-8000-000000000283";
const HAND_REVEALED: &str = "00000000-0000-4000-8000-000000000284";
const POWER_RESTRICTED_ATTACKER: &str = "00000000-0000-4000-8000-000000000285";
const POWER_THREE_DEFENDER: &str = "00000000-0000-4000-8000-000000000286";
const ORCISH_CONSCRIPTS: &str = "00000000-0000-4000-8000-000000000287";
const HIPPARION: &str = "00000000-0000-4000-8000-000000000288";
const POWER_THREE_ATTACKER: &str = "00000000-0000-4000-8000-000000000289";
const ATTACK_ALONE_AURA: &str = "00000000-0000-4000-8000-000000000290";
const ATTACK_ALONE_ATTACKER: &str = "00000000-0000-4000-8000-000000000291";
const ATTACK_ALONE_COMPANION: &str = "00000000-0000-4000-8000-000000000292";
const SNOW_WALKER: &str = "00000000-0000-4000-8000-000000000296";
const SNOW_FOREST: &str = "00000000-0000-4000-8000-000000000297";
const NON_SNOW_FOREST: &str = "00000000-0000-4000-8000-000000000298";

fn place_semantic_permanent(setup: &mut SemanticSetup, oracle: &str, player: PlayerId) -> ObjectId {
    let engine = setup.engine();
    let definition = engine.pack.id_for_oracle(oracle).expect("definition");
    let card = engine
        .objects_in(engine.location(ZoneKind::Library, Some(player)))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(definition))
        .expect("library card");
    let timestamp = engine.state.next_timestamp;
    let request = ZoneChangeRequest::move_to(
        card,
        engine.state.active_game_id(),
        engine.location(ZoneKind::Battlefield, None),
        RegionPlacement::Top,
        ObjectRole::Permanent(PermanentState {
            base_controller: player,
            controlled_since: timestamp,
            tapped: false,
            tap_state_epoch: timestamp,
            phased_out: false,
            damage: DamageState {
                marked: CheckedI64::ZERO,
                deathtouch_sources: Vec::new(),
                last_marked_at: None,
            },
            battlefield_timestamp: timestamp,
            last_declared_attacker_turn: None,
        }),
    );
    let batch = engine.zone_batch(&[request]).expect("zone batch");
    let successor = batch.transitions[0].successors[0].object.id;
    setup
        .stage(vec![MagicEventKind::ZoneChanged(batch)])
        .expect("stage permanent");
    successor
}
const COLOR_EVASIVE: &str = "00000000-0000-4000-8000-000000000293";
const BLACK_CREATURE: &str = "00000000-0000-4000-8000-000000000294";
const COLOR_AURA: &str = "00000000-0000-4000-8000-000000000295";

fn static_combat_cards() -> String {
    format!(
        "{CARDS}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000280","name":"Generic Type Evasive","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Faerie","oracle_text":"This creature can't be blocked by artifact creatures.","power":"2","toughness":"1","keywords":[]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000281","name":"Generic Subtype Walker","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Nomad","oracle_text":"Desertwalk","power":"2","toughness":"2","keywords":["Landwalk"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000282","name":"Generic Artifact Creature","layout":"normal","mana_cost":"{2}","type_line":"Artifact Creature — Golem","oracle_text":"","power":"2","toughness":"2","keywords":[]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000283","name":"Generic Desert","layout":"normal","mana_cost":"","type_line":"Land — Desert","oracle_text":"{T}: Add {C}.","keywords":[],"produced_mana":["C"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000285","name":"Generic Power Restricted Attacker","layout":"normal","mana_cost":"{2}{R}{R}","type_line":"Creature — Goblin Mutant","oracle_text":"Trample\nThis creature can't attack if defending player controls an untapped creature with power 3 or greater.\nThis creature can't block creatures with power 3 or greater.","power":"5","toughness":"3","keywords":["Trample"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000286","name":"Generic Power Three Defender","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Beast","oracle_text":"","power":"3","toughness":"3","keywords":[]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000290","name":"Generic Attack-Alone Aura","layout":"normal","mana_cost":"{1}{R}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +3/+0 and can only attack alone.","power":null,"toughness":null,"keywords":["Enchant"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000291","name":"Generic Attack-Alone Attacker","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Warrior","oracle_text":"","power":"2","toughness":"2","keywords":[]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000292","name":"Generic Attack-Alone Companion","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Warrior","oracle_text":"","power":"2","toughness":"2","keywords":[]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000293","name":"Generic Color Target","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Faerie","oracle_text":"","power":"2","toughness":"2","keywords":[]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000294","name":"Generic Black Creature","layout":"normal","mana_cost":"{1}{B}","type_line":"Creature — Knight","oracle_text":"","power":"2","toughness":"2","colors":["B"],"keywords":[]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000295","name":"Generic Black Scarab","layout":"normal","mana_cost":"{0}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature can't be blocked by black creatures.","keywords":["Enchant"]}"#,
    )
}

fn snow_combat_cards() -> String {
    format!(
        "{}\n{}\n{}\n{}",
        static_combat_cards(),
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000296","name":"Generic Snow Forestwalker","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Dryad","oracle_text":"Snow forestwalk","power":"2","toughness":"2","keywords":[]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000297","name":"Generic Snow Forest","layout":"normal","mana_cost":"","type_line":"Basic Snow Land — Forest","oracle_text":"{T}: Add {G}.","keywords":[],"produced_mana":["G"]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000298","name":"Generic Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"{T}: Add {G}.","keywords":[],"produced_mana":["G"]}"#,
    )
}

fn hand_reveal_cards() -> String {
    format!(
        "{}\n{}",
        static_combat_cards(),
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000284","name":"Generic Open Hand","layout":"normal","mana_cost":"{2}{W}","type_line":"Enchantment","oracle_text":"Play with your hand revealed.","keywords":[]}"#,
    )
}

/// The revealed hand is a live static rule, so it rides with this module
/// rather than taking a test name the accepted inventory does not admit.
fn assert_revealed_hand_projects_to_every_player() {
    for revealed in [false, true] {
        let cards = hand_reveal_cards();
        let controlled: &[&str] = if revealed { &[HAND_REVEALED] } else { &[] };
        let (mut engine, _, _, _, _) =
            setup_battlefield(MatchId(*b"open-hand-000001"), &cards, controlled, &[BEARS]);
        let library = engine.location(ZoneKind::Library, Some(PlayerId(1)));
        let drawn = *engine.objects_in(library).last().expect("library card");
        move_to_zone(
            &mut engine,
            drawn,
            ZoneKind::Hand,
            Some(PlayerId(1)),
            ObjectRole::ZoneCard,
            700,
        );
        let location = engine.location(ZoneKind::Hand, Some(PlayerId(1)));
        let held = engine.objects_in(location).to_vec();
        assert_eq!(held.len(), 1);
        assert_eq!(
            engine.visible_region_objects(location.region, PlayerId(1)),
            held
        );
        assert_eq!(
            engine.visible_region_objects(location.region, PlayerId(2)),
            if revealed { held } else { Vec::new() },
            "the opponent sees a revealed hand and only a revealed hand"
        );
    }
}

fn ice_combat_cards() -> String {
    format!(
        "{CARDS}\n{}\n{}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000287","name":"Generic Orcish Conscripts","layout":"normal","mana_cost":"{R}","type_line":"Creature — Orc","oracle_text":"This creature can't attack unless at least two other creatures attack.\nThis creature can't block unless at least two other creatures block.","power":"2","toughness":"2","keywords":[]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000288","name":"Generic Hipparion","layout":"normal","mana_cost":"{1}{W}","type_line":"Creature — Horse","oracle_text":"This creature can't block creatures with power 3 or greater unless you pay {1}.","power":"1","toughness":"3","keywords":[]}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000289","name":"Generic Power Three","layout":"normal","mana_cost":"{2}{G}","type_line":"Creature — Beast","oracle_text":"","power":"3","toughness":"3","keywords":[]}"#,
    )
}

fn has_block_history(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    engine.state.objects().get(object).is_some_and(|state| {
        state.designations.iter().any(|designation| {
            designation.kind == crate::state::BLOCKED_SINCE_UPKEEP_DESIGNATION
                && designation.value == crate::state::TypedValue::Player(player)
        })
    })
}

/// Hipparion's block is asked to be paid for, can be declined, and commits
/// with unlimited mana.
fn assert_a_block_cost_is_declined_or_paid(cards: &str) {
    let (mut engine, _, mut driver, attackers, blockers) = setup_battlefield(
        MatchId(*b"hipparion-pay-01"),
        cards,
        &[POWER_THREE_ATTACKER],
        &[HIPPARION],
    );
    declare_attack(&mut engine, &mut driver, attackers[0]);
    // The defender's Forests could pay; declining takes the block back.
    let outcome = driver.submit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment {
                blocker: blockers[0],
                attacker: attackers[0],
            }],
        },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("the block's cost is asked for: {outcome:?}");
    };
    assert_eq!(
        driver.submit(
            &mut engine,
            PlayerId(2),
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: crate::ManaPaymentChoice::Cancel,
            },
            String::new(),
        ),
        MagicOutcome::DecisionAborted
    );
    assert!(engine.in_flight.is_none());
    driver.next_command += 1;
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("root game")
        .players
        .get_mut(&PlayerId(2))
        .expect("defending player")
        .unlimited_mana = true;
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment {
                blocker: blockers[0],
                attacker: attackers[0],
            }],
        },
    );
    assert_eq!(
        engine.active_flow().combat.as_ref().expect("combat").stage,
        CombatStage::BlockersDeclared
    );
}

#[test]
fn blocker_controller_pays_for_block_chosen_by_another_player() {
    let cards = ice_combat_cards();
    let (mut engine, _, mut driver, attackers, blockers) = setup_battlefield(
        MatchId(*b"block-pay-others"),
        &cards,
        &[POWER_THREE_ATTACKER],
        &[HIPPARION],
    );
    let declarer = PlayerId(1);
    let payer = PlayerId(2);
    declare_attack(&mut engine, &mut driver, attackers[0]);
    super::grant_blocker_control(&mut engine, declarer);
    let block = MagicCommand::DeclareBlockers {
        blocks: vec![BlockAssignment {
            blocker: blockers[0],
            attacker: attackers[0],
        }],
    };
    let MagicOutcome::SuspendedPayment(cost) =
        driver.submit(&mut engine, declarer, block, String::new())
    else {
        panic!("the defending player's available mana makes the block payable");
    };
    assert_eq!(cost.player, payer);
    assert_eq!(cost.authority, payer);
    let cancel = MagicCommand::ChoosePayment {
        decision_id: cost.id,
        decision_revision: cost.expected_revision,
        choice: crate::ManaPaymentChoice::Cancel,
    };
    assert!(matches!(
        driver.submit(&mut engine, declarer, cancel.clone(), String::new()),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(
        driver.submit(&mut engine, payer, cancel, String::new()),
        MagicOutcome::DecisionAborted
    );
    let combat = engine.active_flow().combat.as_ref().expect("combat");
    assert_eq!(combat.stage, CombatStage::AttackersDeclared);
    assert!(combat.blockers.is_empty());
}

#[test]
fn permanent_type_blocking_prohibition_checks_all_required_types() {
    crate::game::rule_query_effect::source_block_tests::source_specific_block_prohibition_matches_only_its_target_and_source();
    crate::game::rule_query_effect::source_block_tests::source_blocking_rules_preserve_roots_and_expire();
    crate::game::relative_power_tests::both_current_powers_refresh_but_a_declared_block_remains();
    crate::game::relative_power_tests::signed_power_comparison_is_strict_and_belongs_to_the_attacker();
    super::blocker_power::blocker_power_uses_current_characteristics_after_counters();
    super::blocker_power::blockers_at_or_below_each_threshold_are_rejected_and_above_are_legal();
    forced_menace_respects_complete_blocker_groups();
    competing_forced_menace_attackers_allow_a_maximal_legal_declaration();
    forced_menace_preview_retains_unblocked_decision();
    forced_menace_preview_retains_competing_declarations();
    crate::game::forced_blocking::assert_requirement_search();
    crate::game::provoke::tests::captured_requirement_locks_both_incarnations_counts_instances_and_expires();
    super::color_block_power::assert_color_scoped_block_power_restriction_checks_color_and_threshold();
    assert_revealed_hand_projects_to_every_player();
    assert_untapped_defender_power_restriction_checks_live_combat_state();
    let cards = static_combat_cards();
    let (mut engine, _, mut driver, attacker, blocker) = setup_two_creatures(
        MatchId(*b"typed-blocker-01"),
        &cards,
        TYPE_EVASIVE,
        ARTIFACT_CREATURE,
    );
    declare_attack(&mut engine, &mut driver, attacker);
    driver.rejected(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment { blocker, attacker }],
        },
        CommandRejection::IllegalBlocker,
    );
    assert_attached_attack_alone_rejects_a_second_attacker();

    let cards = ice_combat_cards();
    let (mut engine, _, mut driver, attackers, _) = setup_battlefield(
        MatchId(*b"orcish-attack-01"),
        &cards,
        &[ORCISH_CONSCRIPTS],
        &[BEARS],
    );
    driver.enter_attack_declaration(&mut engine);
    driver.rejected(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![attackers[0]],
            defender: PlayerId(2),
            bands: Vec::new(),
        },
        CommandRejection::IllegalAttacker,
    );

    let (mut engine, _, mut driver, attackers, _) = setup_battlefield(
        MatchId(*b"orcish-attack-02"),
        &cards,
        &[ORCISH_CONSCRIPTS, BEARS, BEARS],
        &[BEARS],
    );
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: attackers.clone(),
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    assert!(
        attackers
            .iter()
            .all(|attacker| !has_block_history(&engine, *attacker, PlayerId(1)))
    );

    let (mut engine, _, mut driver, attackers, blockers) = setup_battlefield(
        MatchId(*b"orcish-block-010"),
        &cards,
        &[BEARS],
        &[ORCISH_CONSCRIPTS, BEARS, BEARS],
    );
    declare_attack(&mut engine, &mut driver, attackers[0]);
    driver.rejected(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment {
                blocker: blockers[0],
                attacker: attackers[0],
            }],
        },
        CommandRejection::IllegalBlocker,
    );
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: blockers
                .iter()
                .copied()
                .map(|blocker| BlockAssignment {
                    blocker,
                    attacker: attackers[0],
                })
                .collect(),
        },
    );
    let tracked_attacker = attackers[0];
    let tracked_blocker = blockers[0];
    for player in [PlayerId(1), PlayerId(2)] {
        assert!(has_block_history(&engine, tracked_attacker, player));
        assert!(has_block_history(&engine, tracked_blocker, player));
    }
    engine
        .semantic_reference_graph(PlayerId(1))
        .expect("combat history is public semantic state");
    move_to_zone(
        &mut engine,
        tracked_blocker,
        ZoneKind::Graveyard,
        Some(PlayerId(2)),
        ObjectRole::ZoneCard,
        701,
    );
    assert!(engine.state.objects().get(tracked_blocker).is_none());
    let graveyard = engine.location(ZoneKind::Graveyard, Some(PlayerId(2)));
    let departed = *engine
        .objects_in(graveyard)
        .last()
        .expect("departed blocker");
    let departed_definition = engine
        .card_definition(departed)
        .expect("blocker definition");
    let reentry_timestamp = engine.state.next_timestamp;
    move_to_zone(
        &mut engine,
        departed,
        ZoneKind::Battlefield,
        None,
        ObjectRole::Permanent(PermanentState {
            base_controller: PlayerId(2),
            controlled_since: reentry_timestamp,
            tapped: false,
            tap_state_epoch: reentry_timestamp,
            phased_out: false,
            damage: DamageState {
                marked: CheckedI64::ZERO,
                deathtouch_sources: Vec::new(),
                last_marked_at: None,
            },
            battlefield_timestamp: reentry_timestamp,
            last_declared_attacker_turn: None,
        }),
        702,
    );
    let reentered = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(departed_definition))
        .expect("reentered blocker");
    assert_ne!(reentered, tracked_blocker);
    for player in [PlayerId(1), PlayerId(2)] {
        assert!(!has_block_history(&engine, reentered, player));
    }

    assert_a_block_cost_is_declined_or_paid(&cards);
    colored_blocking_prohibition_checks_matching_color();
}

/// Floats `pool` for `player`, lasting until spent.
fn float(engine: &mut MagicEngine, player: PlayerId, pool: &[(crate::state::ManaKind, i64)]) {
    let source = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("root game")
        .players
        .get_mut(&player)
        .expect("player")
        .mana = pool
        .iter()
        .map(|(kind, amount)| crate::state::ManaUnit {
            kind: *kind,
            amount: (*amount).into(),
            source: crate::state::ObjectReference::Live(source),
            produced_by: vizier_core::EventSeq(0),
            restrictions: Vec::new(),
            riders: Vec::new(),
            snow: false,
            cast_only: None,
            expires: crate::state::ManaExpiry::Never,
        })
        .collect();
}

#[test]
fn a_block_cost_is_paid_with_the_floating_mana_chosen() {
    // Hipparion's {1} to block a big creature is asked for: the defender
    // chooses the colorless, and the red floats on.
    let cards = ice_combat_cards();
    let (mut engine, _, mut driver, attackers, blockers) = setup_battlefield(
        MatchId(*b"hipparion-float1"),
        &cards,
        &[POWER_THREE_ATTACKER],
        &[HIPPARION],
    );
    declare_attack(&mut engine, &mut driver, attackers[0]);
    float(
        &mut engine,
        PlayerId(2),
        &[
            (crate::state::ManaKind::Red, 1),
            (crate::state::ManaKind::Colorless, 1),
        ],
    );
    let outcome = driver.submit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment {
                blocker: blockers[0],
                attacker: attackers[0],
            }],
        },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("the block's cost is asked for: {outcome:?}");
    };
    assert_eq!(payment.subject, crate::PaymentSubject::CombatDeclaration);
    let choose = |choice| MagicCommand::ChoosePayment {
        decision_id: payment.id,
        decision_revision: payment.expected_revision,
        choice,
    };
    assert_eq!(
        driver.submit(
            &mut engine,
            PlayerId(2),
            choose(crate::game::test_support::commit_staged()),
            String::new()
        ),
        MagicOutcome::Rejected(CommandRejection::CannotPay),
        "unchosen floating mana pays nothing"
    );
    let outcome = driver.submit(
        &mut engine,
        PlayerId(2),
        choose(crate::ManaPaymentChoice::Pay(crate::PaymentSelection {
            floating: vec![1],
            ..crate::PaymentSelection::default()
        })),
        String::new(),
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(
        engine.active_flow().combat.as_ref().expect("combat").stage,
        CombatStage::BlockersDeclared
    );
    let pool = &engine.player(PlayerId(2)).expect("defender").mana;
    assert_eq!(pool.len(), 1);
    assert_eq!(pool[0].kind, crate::state::ManaKind::Red);
}

#[test]
fn a_block_cost_is_paid_by_tapping_a_land_as_blockers_are_declared() {
    // Mana empties between steps, so a block's cost is paid with mana made
    // while the declaration is made (509.1e): here a Forest.
    let cards = ice_combat_cards();
    let (mut engine, _, mut driver, attackers, blockers) = setup_battlefield(
        MatchId(*b"hipparion-tapped"),
        &cards,
        &[POWER_THREE_ATTACKER],
        &[HIPPARION],
    );
    declare_attack(&mut engine, &mut driver, attackers[0]);
    driver.checkpoint(&engine);
    let outcome = driver.submit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment {
                blocker: blockers[0],
                attacker: attackers[0],
            }],
        },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("the block's cost is asked for: {outcome:?}");
    };
    let forest = *payment.sources.first().expect("a Forest pays");
    let outcome = driver.submit(
        &mut engine,
        PlayerId(2),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: crate::ManaPaymentChoice::Pay(crate::PaymentSelection {
                sources: vec![forest],
                ..crate::PaymentSelection::default()
            }),
        },
        String::new(),
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(
        engine.active_flow().combat.as_ref().expect("combat").stage,
        CombatStage::BlockersDeclared
    );
    assert!(matches!(
        &engine.state.objects().get(forest.source).expect("forest").role,
        ObjectRole::Permanent(permanent) if permanent.tapped
    ));
}

#[test]
fn a_search_announces_a_block_that_costs_mana_with_its_payment() {
    let cards = ice_combat_cards();
    let (mut engine, _, mut driver, attackers, _) = setup_battlefield(
        MatchId(*b"hipparion-search"),
        &cards,
        &[POWER_THREE_ATTACKER],
        &[HIPPARION],
    );
    declare_attack(&mut engine, &mut driver, attackers[0]);
    let root = crate::HypotheticalPosition::from_engine(engine);
    let decisions = root.decisions(64, 100_000).expect("decisions");
    let paid = decisions
        .edges
        .iter()
        .find(|edge| {
            matches!(
                edge.decision.steps.first().map(|step| &step.kind),
                Some(crate::SimulationActionKind::Block(_))
            ) && edge.decision.steps.len() > 1
        })
        .expect("the block is one decision with its payment");
    let position = paid.position.as_ref().expect("an announcement is forked");
    assert!(!position.announcement_pending(), "the payment is complete");
    assert_eq!(
        position
            .engine()
            .active_flow()
            .combat
            .as_ref()
            .expect("combat")
            .stage,
        CombatStage::BlockersDeclared
    );
}

#[test]
fn typed_landwalk_subtype_checks_defending_players_lands() {
    let cards = static_combat_cards();
    let (mut engine, _, mut driver, attackers, defenders) = setup_battlefield(
        MatchId(*b"subtype-walk-001"),
        &cards,
        &[SUBTYPE_WALKER],
        &[BEARS, DESERT],
    );
    let attacker = attackers[0];
    let blocker = defenders[0];
    declare_attack(&mut engine, &mut driver, attacker);
    driver.rejected(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment { blocker, attacker }],
        },
        CommandRejection::IllegalBlocker,
    );

    let cards = snow_combat_cards();
    let (mut engine, _, mut driver, attackers, defenders) = setup_battlefield(
        MatchId(*b"snow-walk-000001"),
        &cards,
        &[SNOW_WALKER],
        &[BEARS, SNOW_FOREST],
    );
    let attacker = attackers[0];
    let blocker = defenders[0];
    declare_attack(&mut engine, &mut driver, attacker);
    driver.rejected(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment { blocker, attacker }],
        },
        CommandRejection::IllegalBlocker,
    );

    let (mut engine, _, mut driver, attackers, defenders) = setup_battlefield(
        MatchId(*b"snow-walk-000002"),
        &cards,
        &[SNOW_WALKER],
        &[BEARS, NON_SNOW_FOREST],
    );
    let attacker = attackers[0];
    let blocker = defenders[0];
    declare_attack(&mut engine, &mut driver, attacker);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment { blocker, attacker }],
        },
    );
}

fn assert_untapped_defender_power_restriction_checks_live_combat_state() {
    let cards = static_combat_cards();
    let (mut engine, _, mut driver, attacker, defender) = setup_two_creatures(
        MatchId(*b"attack-power-001"),
        &cards,
        POWER_RESTRICTED_ATTACKER,
        POWER_THREE_DEFENDER,
    );
    assert!(!engine.can_attack(attacker, PlayerId(1)));
    driver.enter_attack_declaration(&mut engine);
    driver.rejected(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![attacker],
            defender: PlayerId(2),
            bands: Vec::new(),
        },
        CommandRejection::IllegalAttacker,
    );

    let ObjectRole::Permanent(permanent) = &mut engine
        .state
        .objects_mut()
        .get_mut(defender)
        .expect("power-three defender")
        .role
    else {
        panic!("power-three defender permanent")
    };
    permanent.tapped = true;
    assert!(engine.can_attack(attacker, PlayerId(1)));
}

fn assert_attached_attack_alone_rejects_a_second_attacker() {
    let cards = static_combat_cards();
    let pack = CardPack::from_json_lines(&cards).expect("card pack");
    let aura_definition = pack.id_for_oracle(ATTACK_ALONE_AURA).expect("definition");
    let attacker_definition = pack
        .id_for_oracle(ATTACK_ALONE_ATTACKER)
        .expect("definition");
    let companion_definition = pack
        .id_for_oracle(ATTACK_ALONE_COMPANION)
        .expect("definition");
    let bear_definition = pack.id_for_oracle(BEARS).expect("definition");
    let engine = MagicEngine::new(
        MatchId(*b"attack-alone-001"),
        [1; 32],
        pack,
        [
            (
                PlayerId(1),
                vec![aura_definition, attacker_definition, companion_definition],
            ),
            (PlayerId(2), vec![bear_definition]),
        ],
    )
    .expect("engine");
    let mut setup = SemanticSetup::new(engine).expect("semantic setup");
    let aura = place_semantic_permanent(&mut setup, ATTACK_ALONE_AURA, PlayerId(1));
    let attacker = place_semantic_permanent(&mut setup, ATTACK_ALONE_ATTACKER, PlayerId(1));
    let companion = place_semantic_permanent(&mut setup, ATTACK_ALONE_COMPANION, PlayerId(1));
    let attachment = crate::game::aura_resolution::attachment_event(setup.engine(), aura, attacker)
        .expect("attachment");
    setup.stage(vec![attachment]).expect("stage attachment");
    let mut engine = setup.finish().expect("finish semantic setup");
    let mut driver = Driver::new();
    assert_eq!(
        engine
            .rules_query()
            .current_characteristics(attacker)
            .expect("attacker characteristics")
            .power
            .map(CheckedI64::get),
        Some(5)
    );

    driver.enter_attack_declaration(&mut engine);
    driver.rejected(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![attacker, companion],
            defender: PlayerId(2),
            bands: Vec::new(),
        },
        CommandRejection::IllegalAttacker,
    );
}

fn colored_blocking_prohibition_checks_matching_color() {
    let cards = static_combat_cards();
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"color-blocker-01"),
        &cards,
        &[FOREST, COLOR_AURA, COLOR_EVASIVE],
        &[FOREST, BLACK_CREATURE, FOREST],
        3,
    );
    let attacker = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, COLOR_EVASIVE);
    let aura = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, COLOR_AURA);
    let blocker = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, BLACK_CREATURE);
    let timestamp = engine.state.next_timestamp;
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let requests = [(PlayerId(1), attacker), (PlayerId(2), blocker)].map(|(player, object)| {
        ZoneChangeRequest::move_to(
            object,
            engine.state.active_game_id(),
            battlefield,
            RegionPlacement::Top,
            ObjectRole::Permanent(PermanentState {
                base_controller: player,
                controlled_since: timestamp,
                tapped: false,
                tap_state_epoch: timestamp,
                phased_out: false,
                damage: DamageState {
                    marked: 0.into(),
                    deathtouch_sources: Vec::new(),
                    last_marked_at: None,
                },
                battlefield_timestamp: timestamp,
                last_declared_attacker_turn: None,
            }),
        )
    });
    let batch = propose_zone_changes(
        &engine.state,
        &ZoneChangeContext {
            catalog: engine.pack.catalog(),
            characteristic_rules: &engine.characteristic_rules,
        },
        &requests,
    )
    .expect("combat setup batch");
    let attacker = batch.transitions[0].successors[0].object.id;
    let blocker = batch.transitions[1].successors[0].object.id;
    assert!(matches!(
        engine.commit(
            MagicCommandMeta {
                match_id: MatchId(*b"color-blocker-01"),
                command_id: ClientCommandId(100),
                actor: ActorId(1),
                player: PlayerId(1),
                base_revision: engine.state.revision,
                origin: crate::CommandOrigin::System,
            },
            RulesSource::Rule(RuleTag(998)),
            vec![MagicEventKind::ZoneChanged(batch)],
        ),
        MagicOutcome::Committed(_)
    ));
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let mut driver = Driver::new();
    driver.cast_target(&mut engine, PlayerId(1), aura, Target::Object(attacker));
    driver.pass_window(&mut engine);
    let live_aura = object_in(&engine, None, ZoneKind::Battlefield, COLOR_AURA);
    assert_eq!(
        engine.rules_query().attached_object(live_aura),
        Some(attacker),
        "aura attachment"
    );
    let color_restrictions = crate::state::cant_be_blocked_by_colors(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        attacker,
    );
    assert!(
        color_restrictions
            .as_ref()
            .is_ok_and(|restrictions| !restrictions.is_empty()),
        "attached color restriction was not installed"
    );
    declare_attack(&mut engine, &mut driver, attacker);
    driver.rejected(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment { blocker, attacker }],
        },
        CommandRejection::IllegalBlocker,
    );
}

const LURED_MENACE: &str = "00000000-0000-4000-8000-000000000910";

fn lured_menace_cards() -> String {
    format!(
        "{}\n{}",
        combat_keyword_cards(),
        include_str!("../../../../fixtures/tests/forced-blocking.jsonl")
    )
}

fn forced_menace_respects_complete_blocker_groups() {
    let cards = lured_menace_cards();
    for number in [1, 2] {
        let defenders = vec![BEARS; number];
        let (mut engine, _, mut driver, attackers, blockers) = setup_battlefield(
            MatchId(*b"forced-menace-01"),
            &cards,
            &[LURED_MENACE],
            &defenders,
        );
        declare_attack(&mut engine, &mut driver, attackers[0]);
        driver.checkpoint(&engine);
        if number == 2 {
            driver.rejected(
                &mut engine,
                PlayerId(2),
                MagicCommand::DeclareBlockers { blocks: Vec::new() },
                CommandRejection::IllegalBlocker,
            );
            driver.commit(
                &mut engine,
                PlayerId(2),
                MagicCommand::DeclareBlockers {
                    blocks: blockers
                        .iter()
                        .map(|blocker| BlockAssignment {
                            blocker: *blocker,
                            attacker: attackers[0],
                        })
                        .collect(),
                },
            );
        } else {
            driver.commit(
                &mut engine,
                PlayerId(2),
                MagicCommand::DeclareBlockers { blocks: Vec::new() },
            );
        }
    }
}

fn competing_forced_menace_attackers_allow_a_maximal_legal_declaration() {
    let cards = lured_menace_cards();
    let (mut engine, _, mut driver, attackers, blockers) = setup_battlefield(
        MatchId(*b"forced-menace-02"),
        &cards,
        &[
            "00000000-0000-4000-8000-000000000911",
            "00000000-0000-4000-8000-000000000912",
        ],
        &[BEARS, FLYER, "00000000-0000-4000-8000-000000000913"],
    );
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: attackers.clone(),
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    driver.pass_window(&mut engine);
    driver.checkpoint(&engine);
    driver.rejected(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers { blocks: Vec::new() },
        CommandRejection::IllegalBlocker,
    );
    // The shared flyer cannot support both menace groups with capacity one.
    // Either legal pair satisfies two requirements; requiring all three is impossible.
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![
                BlockAssignment {
                    blocker: blockers[0],
                    attacker: attackers[0],
                },
                BlockAssignment {
                    blocker: blockers[1],
                    attacker: attackers[0],
                },
            ],
        },
    );
}

fn forced_menace_preview_retains_unblocked_decision() {
    let cards = lured_menace_cards();
    let (mut engine, _, mut driver, attackers, _) = setup_battlefield(
        MatchId(*b"forced-menace-03"),
        &cards,
        &[LURED_MENACE],
        &[BEARS],
    );
    declare_attack(&mut engine, &mut driver, attackers[0]);
    for player in [PlayerId(1), PlayerId(2)] {
        engine
            .semantic_reference_graph(player)
            .expect("public combat root");
    }
    let root = crate::HypotheticalPosition::from_engine(engine);
    let decisions = root.decisions(64, 100_000).expect("blocking decisions");
    assert!(
        decisions.edges.iter().any(|edge| matches!(
            edge.decision.steps.first().map(|step| &step.kind),
            Some(crate::SimulationActionKind::Block(blocks)) if blocks.is_empty()
        ) && edge
            .reached(&root, 100_000)
            .expect("declaration replay")
            .is_some()),
        "unblocked combat remains a legal issued decision"
    );
}

fn forced_menace_preview_retains_competing_declarations() {
    let cards = lured_menace_cards();
    let (mut engine, _, mut driver, attackers, _) = setup_battlefield(
        MatchId(*b"forced-menace-04"),
        &cards,
        &[
            "00000000-0000-4000-8000-000000000911",
            "00000000-0000-4000-8000-000000000912",
        ],
        &[BEARS, FLYER, "00000000-0000-4000-8000-000000000913"],
    );
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers,
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    driver.pass_window(&mut engine);
    let root = crate::HypotheticalPosition::from_engine(engine);
    let decisions = root.decisions(64, 100_000).expect("blocking decisions");
    let legal_pairs = decisions
        .edges
        .iter()
        .filter(|edge| {
            matches!(
                edge.decision.steps.first().map(|step| &step.kind),
                Some(crate::SimulationActionKind::Block(blocks)) if blocks.len() == 2
            ) && edge
                .reached(&root, 100_000)
                .expect("declaration replay")
                .is_some()
        })
        .count();
    assert_eq!(legal_pairs, 2, "both maximal legal pairs remain selectable");
}
