use super::*;
#[path = "time_vault_continuation_tests.rs"]
pub(crate) mod continuation;
const TIME_VAULT: &str = "99d4d99d-cf56-45aa-aa39-a250695612f2";

fn cards() -> String {
    format!(
        "{CARDS}\n{}",
        include_str!("../../../../fixtures/cards/untap-continuation.jsonl")
    )
}

fn setup(vault_count: usize) -> (MagicEngine, crate::state::MagicState, Driver, Vec<ObjectId>) {
    let card_source = cards();
    let vaults = vec![TIME_VAULT; vault_count];
    let (mut engine, _, driver, _, vaults) =
        setup_battlefield(MatchId(*b"time-vault-test1"), &card_source, &[], &vaults);
    for vault in &vaults {
        let ObjectRole::Permanent(permanent) =
            &mut engine.state.objects_mut().get_mut(*vault).unwrap().role
        else {
            panic!("Time Vault permanent")
        };
        permanent.tapped = true;
    }
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let initial = engine.state.clone();
    (engine, initial, driver, vaults)
}

fn advance_to_replacement(
    engine: &mut MagicEngine,
    driver: &mut Driver,
) -> crate::PendingReplacementDecision {
    let active = engine.active_player().expect("active player");
    loop {
        if engine.active_flow().turn.phase == PhaseKind::Ending
            && engine.active_flow().turn.step == Some(StepKind::End)
        {
            let PriorityState::Window {
                holder, ref passed, ..
            } = engine.active_flow().priority
            else {
                panic!("end-step priority")
            };
            if passed.is_empty() {
                driver.commit(engine, holder, MagicCommand::PassPriority);
                continue;
            }
            let mut outcome = driver.submit(
                engine,
                holder,
                MagicCommand::PassPriority,
                "begin prospective turn".to_owned(),
            );
            // A crowded hand is asked about first, inside the same boundary.
            if let MagicOutcome::SuspendedObjectGroup(discard) = &outcome {
                let count = usize::try_from(discard.minimum).expect("discard count");
                let command = discard
                    .choose(discard.candidates[..count].to_vec())
                    .expect("cleanup discard");
                let meta = driver.meta(engine, discard.player);
                outcome = engine.submit(meta, command);
                driver.next_command += 1;
            }
            let MagicOutcome::SuspendedReplacement(decision) = outcome else {
                panic!("turn replacement: {outcome:?}")
            };
            return decision;
        }
        match engine.active_flow().priority {
            PriorityState::Window { .. } => driver.pass_window(engine),
            PriorityState::TriggerPlacement { .. } => panic!("unexpected trigger placement"),
            PriorityState::Unavailable => match engine.active_flow().turn.step {
                Some(StepKind::DeclareAttackers) => driver.commit(
                    engine,
                    active,
                    MagicCommand::DeclareAttackers {
                        attacker_defenders: Vec::new(),
                        attackers: Vec::new(),
                        defender: engine.next_player(active),
                        bands: Vec::new(),
                    },
                ),
                Some(StepKind::DeclareBlockers) => driver.commit(
                    engine,
                    engine.next_player(active),
                    MagicCommand::DeclareBlockers { blocks: Vec::new() },
                ),
                step => panic!("unexpected unavailable priority at {step:?}"),
            },
        }
    }
}

fn answer(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    decision: &crate::PendingReplacementDecision,
    option: u32,
) -> MagicOutcome {
    let command = decision.choose(option).expect("replacement answer");
    let meta = driver.meta(engine, decision.player);
    let outcome = engine.submit(meta, command.clone());
    assert_eq!(
        engine.submit(meta, command),
        outcome,
        "resume is idempotent"
    );
    driver.next_command += 1;
    outcome
}

fn tapped(engine: &MagicEngine, object: ObjectId) -> bool {
    matches!(
        &engine.state.objects().get(object).expect("permanent").role,
        ObjectRole::Permanent(permanent) if permanent.tapped
    )
}

#[test]
fn choosing_time_vault_skips_the_prospective_turn_and_untaps_only_that_source() {
    let (mut engine, initial, mut driver, vaults) = setup(2);
    let decision = advance_to_replacement(&mut engine, &mut driver);
    assert_eq!(decision.player, PlayerId(2));
    assert_eq!(
        decision
            .options
            .iter()
            .map(|option| option.source.expect("source"))
            .collect::<Vec<_>>(),
        vaults
    );

    let outcome = answer(&mut engine, &mut driver, &decision, 2);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(engine.active_player(), Some(PlayerId(1)));
    assert!(tapped(&engine, vaults[0]));
    assert!(!tapped(&engine, vaults[1]));
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn declining_time_vault_begins_the_prospective_turn_without_untapping_it() {
    let (mut engine, initial, mut driver, vaults) = setup(1);
    let decision = advance_to_replacement(&mut engine, &mut driver);
    let outcome = answer(&mut engine, &mut driver, &decision, 0);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(engine.active_player(), Some(PlayerId(2)));
    assert!(tapped(&engine, vaults[0]));
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

#[test]
fn skipping_an_extra_turn_consumes_only_that_grant() {
    let (mut engine, initial, mut driver, vaults) = extra_turn_on_opponents_turn();
    let decision = advance_to_replacement(&mut engine, &mut driver);
    let outcome = answer(&mut engine, &mut driver, &decision, 1);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(engine.active_player(), Some(PlayerId(2)));
    assert_eq!(engine.active_flow().turn.upcoming_turns_len(), 0);
    assert!(!tapped(&engine, vaults[0]));
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("replay"),
        engine.state
    );
}

fn extra_turn_on_opponents_turn() -> (MagicEngine, crate::state::MagicState, Driver, Vec<ObjectId>)
{
    let (mut engine, _, mut driver, vaults) = setup(1);
    let ObjectRole::Permanent(vault) =
        &mut engine.state.objects_mut().get_mut(vaults[0]).unwrap().role
    else {
        panic!("Time Vault permanent")
    };
    vault.tapped = false;
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let initial = engine.state.clone();

    driver.commit(&mut engine, PlayerId(1), MagicCommand::PassPriority);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: vaults[0],
                ability_ordinal: 3,
            },
        },
    );
    driver.pass_window(&mut engine);
    assert_eq!(engine.active_flow().turn.upcoming_turns_len(), 1);
    assert_eq!(
        engine
            .active_flow()
            .turn
            .schedule()
            .expect("schedule")
            .upcoming_turns[0]
            .player,
        PlayerId(2)
    );

    (engine, initial, driver, vaults)
}

#[test]
fn an_opponents_extra_turn_preserves_the_next_normal_turn_after_restore() {
    let (mut engine, initial, mut driver, _) = extra_turn_on_opponents_turn();
    for normal_player in [PlayerId(1), PlayerId(2)] {
        let decision = advance_to_replacement(&mut engine, &mut driver);
        engine = MagicEngine::from_serialization_record(
            engine.pack.clone(),
            engine.serialization_record(),
        )
        .expect("restore the prospective extra or normal turn");
        let outcome = answer(&mut engine, &mut driver, &decision, 0);
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        assert_eq!(engine.active_player(), Some(PlayerId(2)));
        assert_eq!(engine.active_flow().turn.normal_turn_player, normal_player);
        assert_eq!(engine.active_flow().turn.upcoming_turns_len(), 0);
        let after = engine.serialization_record();
        engine = MagicEngine::from_serialization_record(engine.pack.clone(), after.clone())
            .expect("restore inside the extra or normal turn");
        assert_eq!(engine.serialization_record(), after);
    }
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).expect("turn order replay"),
        engine.state
    );
}
