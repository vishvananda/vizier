use super::{
    CardPack, CommandRejection, MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation,
    ManaPaymentChoice, MatchId, ObjectId, PlayerId, StepKind, ZoneKind, committed, meta, object_in,
    pass, submit,
};
use crate::game::test_support::{declare_attack, setup_two_creatures};
use crate::{AbilityActivation, BlockAssignment};

const SOURCE: &str = "00000000-0000-4000-8000-000000000329";
const SPELL: &str = "00000000-0000-4000-8000-000000000330";
const BLOCKED_BRAWLER: &str = "00000000-0000-4000-8000-000000000331";
const COUNTER_MANA_SOURCE: &str = "00000000-0000-4000-8000-000000000334";
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000329","name":"Generic Step Mana Artifact","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{T}: Add {C}. Activate only during the end of combat step and only once each turn.\n{0}: Untap this artifact."}
{"oracle_id":"00000000-0000-4000-8000-000000000330","name":"Generic Paid Instant","layout":"normal","mana_cost":"{2}","type_line":"Instant","oracle_text":"Generic Paid Instant deals 1 damage to each creature and each player."}"#;
const COUNTER_MANA_CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000334","name":"Generic Counter Mana Artifact","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"This artifact enters with two ice counters on it.\nRemove an ice counter from this artifact: Add {C}."}"#;

#[test]
fn mana_step_limits_gate_explicit_and_automatic_payment_and_track_each_source() {
    crate::game::cost_power_up::tests::assert_mana_cost_reduction_matches_types_and_overflows_only_into_generic();
    crate::game::cost_power_up::tests::assert_power_up_lifetime_survives_turn_change_and_checkpoint(
    );
    super::activation_exhaust::exhaust_mana_ability_is_unavailable_after_untapping_and_next_turn();
    let (mut engine, sources, spell, mut command) = prepared_engine();
    let initial = engine.initial_state().clone();
    let player = PlayerId(1);
    assert!(engine.available_mana_abilities(player).is_empty());
    assert!(matches!(
        engine.submit(
            meta(&engine, player, command),
            MagicCommand::ActivateManaAbility {
                activation: mana(sources[0]),
            }
        ),
        MagicOutcome::Rejected(CommandRejection::ManaSourceUnavailable)
    ));
    command += 1;
    assert!(matches!(
        engine.submit(
            meta(&engine, player, command),
            MagicCommand::CastSpell { object: spell }
        ),
        MagicOutcome::Rejected(CommandRejection::CannotPay)
    ));
    command += 1;
    advance_to_end_of_combat(&mut engine, &mut command);
    assert_eq!(engine.available_mana_abilities(player).len(), 3);
    let MagicOutcome::SuspendedPayment(payment) = engine.submit(
        meta(&engine, player, command),
        MagicCommand::CastSpell { object: spell },
    ) else {
        panic!("payment decision");
    };
    committed(&engine.submit(
        meta(&engine, player, command),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::auto_pay(),
        },
    ));
    command += 1;
    pass(&mut engine, player, &mut command);
    pass(&mut engine, PlayerId(2), &mut command);
    let available = engine.available_mana_abilities(player);
    let [remaining] = available.as_slice() else {
        panic!("one source left");
    };
    submit(
        &mut engine,
        player,
        &mut command,
        MagicCommand::ActivateManaAbility {
            activation: *remaining,
        },
    );
    for source in &sources {
        submit(
            &mut engine,
            player,
            &mut command,
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source: *source,
                    ability_ordinal: 1,
                },
            },
        );
        pass(&mut engine, player, &mut command);
        pass(&mut engine, PlayerId(2), &mut command);
    }
    assert!(
        engine
            .project(player)
            .battlefield
            .iter()
            .all(|object| !object.tapped)
    );
    assert!(engine.available_mana_abilities(player).is_empty());
    for source in sources {
        let definition = engine
            .effective_mana_ability_definition(source, 0)
            .expect("mana ability");
        assert_eq!(
            super::super::activation::activation_count(
                &engine,
                &crate::state::ObjectReference::Live(source),
                definition.id
            ),
            1
        );
    }
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
    super::super::payment::mana_production::counted_tests::zero_counted_mana_pays_tap_cost_without_producing_a_unit();
    assert_counter_mana_ability_cost_is_offered_consumed_and_replayable();
    super::variable_source_counter::assert_variable_source_counter_mana_pays_the_selected_count_before_producing_mana();
}

fn assert_counter_mana_ability_cost_is_offered_consumed_and_replayable() {
    let pack = CardPack::from_json_lines(COUNTER_MANA_CARDS).expect("counter mana pack");
    let definition = pack
        .id_for_oracle(COUNTER_MANA_SOURCE)
        .expect("counter mana source");
    let player = PlayerId(1);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"counter-mana-pay"),
        [2; 32],
        pack,
        [(player, vec![definition]), (PlayerId(2), vec![definition])],
        1,
    )
    .expect("counter mana game");
    let initial = engine.initial_state().clone();
    let mut command = 1;
    let source = object_in(&engine, Some(player), ZoneKind::Hand, COUNTER_MANA_SOURCE);
    submit(
        &mut engine,
        player,
        &mut command,
        MagicCommand::CastSpell { object: source },
    );
    pass(&mut engine, player, &mut command);
    pass(&mut engine, PlayerId(2), &mut command);
    let source = object_in(&engine, None, ZoneKind::Battlefield, COUNTER_MANA_SOURCE);

    for expected_counters in [1, 0] {
        let available = engine.available_mana_abilities(player);
        let [activation] = available.as_slice() else {
            panic!("one available counter-backed mana ability");
        };
        submit(
            &mut engine,
            player,
            &mut command,
            MagicCommand::ActivateManaAbility {
                activation: *activation,
            },
        );
        assert_eq!(
            engine
                .state
                .objects()
                .get(source)
                .and_then(|object| object.counters.get(&super::super::ICE_COUNTER))
                .map_or(0, |count| count.get()),
            expected_counters
        );
    }
    assert!(engine.available_mana_abilities(player).is_empty());
    assert_eq!(
        engine
            .project(player)
            .players
            .into_iter()
            .find(|candidate| candidate.id == player)
            .expect("player")
            .mana
            .colorless,
        2
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn blocked_source_limit_requires_the_relation_and_tracks_the_turn() {
    crate::game::owner_bound_evasion::block_exception_matches_owner_player_and_current_permanent_controller();
    crate::game::station_tests::assert_counter_gated_animation_and_ability_grants();
    super::activation_exhaust::exhaust_tracks_ability_and_object_before_resolution_across_turns_and_reentry();
    let cards = format!(
        "{}\n{}",
        super::CARDS,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000331","name":"Generic Blocked Brawler","layout":"normal","mana_cost":"{0}","type_line":"Creature — Wolverine","oracle_text":"{0}: This creature gets +2/+0 until end of turn. Activate only during the declare blockers step, only if at least one creature is blocking this creature, and only once each turn.","power":"2","toughness":"2"}"#,
    );
    let (mut engine, initial, mut driver, brawler, blocker) = setup_two_creatures(
        MatchId(*b"blocked-limit-01"),
        &cards,
        BLOCKED_BRAWLER,
        super::BEARS,
    );
    let activation = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source: brawler,
            ability_ordinal: 0,
        },
    };
    driver.rejected(
        &mut engine,
        PlayerId(1),
        activation.clone(),
        CommandRejection::CannotPay,
    );
    declare_attack(&mut engine, &mut driver, brawler);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment {
                blocker,
                attacker: brawler,
            }],
        },
    );
    driver.commit(&mut engine, PlayerId(1), activation.clone());
    driver.pass_window(&mut engine);
    assert_eq!(
        engine
            .current_characteristics(brawler)
            .expect("current brawler")
            .power
            .expect("creature power")
            .get(),
        4
    );
    driver.rejected(
        &mut engine,
        PlayerId(1),
        activation,
        CommandRejection::CannotPay,
    );
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );

    let (mut engine, _, mut driver, brawler, _) = setup_two_creatures(
        MatchId(*b"unblocked-limit1"),
        &cards,
        BLOCKED_BRAWLER,
        super::BEARS,
    );
    declare_attack(&mut engine, &mut driver, brawler);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers { blocks: Vec::new() },
    );
    driver.rejected(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: brawler,
                ability_ordinal: 0,
            },
        },
        CommandRejection::CannotPay,
    );
    super::activation_condition_flying::assert_controlled_flying_creature_activation_guard();
}

fn mana(source: ObjectId) -> ManaAbilityActivation {
    ManaAbilityActivation {
        source,
        ability_ordinal: 0,
        mana_kind: None,
        sacrifice: None,
        counters_removed: None,
    }
}

fn prepared_engine() -> (MagicEngine, Vec<ObjectId>, ObjectId, u64) {
    let pack = CardPack::from_json_lines(CARDS).expect("timed mana pack");
    let source = pack.id_for_oracle(SOURCE).expect("source");
    let spell = pack.id_for_oracle(SPELL).expect("spell");
    let player = PlayerId(1);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"step-mana-limits"),
        [1; 32],
        pack,
        [
            (player, vec![source, source, source, spell]),
            (PlayerId(2), vec![spell; 4]),
        ],
        4,
    )
    .expect("timed mana game");
    let mut command = 1;
    for _ in 0..3 {
        let object = object_in(&engine, Some(player), ZoneKind::Hand, SOURCE);
        submit(
            &mut engine,
            player,
            &mut command,
            MagicCommand::CastSpell { object },
        );
        pass(&mut engine, player, &mut command);
        pass(&mut engine, PlayerId(2), &mut command);
    }
    let sources = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    let spell = object_in(&engine, Some(player), ZoneKind::Hand, SPELL);
    (engine, sources, spell, command)
}

fn advance_to_end_of_combat(engine: &mut MagicEngine, command: &mut u64) {
    for _ in 0..20 {
        if engine.active_flow().turn.step == Some(StepKind::EndOfCombat) {
            return;
        }
        if let Some(holder) = engine.priority_holder() {
            pass(engine, holder, command);
        } else if engine.active_flow().turn.step == Some(StepKind::DeclareAttackers) {
            submit(
                engine,
                PlayerId(1),
                command,
                MagicCommand::DeclareAttackers {
                    attacker_defenders: Vec::new(),
                    attackers: Vec::new(),
                    defender: PlayerId(2),
                    bands: Vec::new(),
                },
            );
        } else if engine.active_flow().turn.step == Some(StepKind::DeclareBlockers) {
            submit(
                engine,
                PlayerId(2),
                command,
                MagicCommand::DeclareBlockers { blocks: Vec::new() },
            );
        } else {
            panic!(
                "unexpected combat decision: {:?}",
                engine.active_flow().turn.step
            );
        }
    }
    panic!("end of combat not reached");
}
