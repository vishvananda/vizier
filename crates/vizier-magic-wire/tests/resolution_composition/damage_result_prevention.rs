use super::*;

fn commit(engine: &mut MagicEngine, next: &mut u64, player: PlayerId, command: MagicCommand) {
    let outcome = engine.submit(meta(engine, player, *next), command);
    *next += 1;
    assert!(
        matches!(outcome, MagicOutcome::Committed(_)),
        "setup: {outcome:?}"
    );
}

fn ready(subject: &str, shields: usize) -> (MagicEngine, u64) {
    let pack = pack(subject);
    let mut deck = vec![pack.id_for_name("Library Filler").unwrap(); 20];
    deck.extend([
        pack.id_for_name(subject).unwrap(),
        pack.id_for_name("Result Shield").unwrap(),
    ]);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"damage-result!!!"),
        [39; 32],
        pack,
        [(A, deck.clone()), (B, deck)],
        2,
    )
    .unwrap();
    let mut next = 1;
    let shield = object(&engine, "Result Shield", ZoneKind::Hand);
    commit(
        &mut engine,
        &mut next,
        A,
        MagicCommand::CastSpell { object: shield },
    );
    commit(&mut engine, &mut next, A, MagicCommand::PassPriority);
    commit(&mut engine, &mut next, B, MagicCommand::PassPriority);
    let source = object(&engine, "Result Shield", ZoneKind::Battlefield);
    for _ in 0..shields {
        let outcome = engine.submit(
            meta(&engine, A, next),
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
        );
        let MagicOutcome::Suspended(decision) = outcome else {
            panic!("shield: {outcome:?}")
        };
        let command = decision
            .choose_single(vizier_magic_wire::Target::Player(A))
            .unwrap();
        commit(&mut engine, &mut next, A, command);
        commit(&mut engine, &mut next, A, MagicCommand::PassPriority);
        commit(&mut engine, &mut next, B, MagicCommand::PassPriority);
    }
    let card = object(&engine, subject, ZoneKind::Hand);
    commit(
        &mut engine,
        &mut next,
        A,
        MagicCommand::CastSpell { object: card },
    );
    commit(&mut engine, &mut next, A, MagicCommand::PassPriority);
    if subject == "Library Device" {
        commit(&mut engine, &mut next, B, MagicCommand::PassPriority);
        let source = object(&engine, subject, ZoneKind::Battlefield);
        commit(
            &mut engine,
            &mut next,
            A,
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            },
        );
        commit(&mut engine, &mut next, A, MagicCommand::PassPriority);
    }
    (engine, next)
}

fn answer(
    engine: &mut MagicEngine,
    id: u64,
    remaining: usize,
    mode: ExecutionMode,
) -> MagicOutcome {
    let decision = engine
        .project(A)
        .damage_order
        .expect("damage interception choice");
    assert_eq!(decision.options.len(), remaining);
    assert!(engine.project(B).damage_order.is_none());
    assert_eq!(engine.state().root_instance().players[&A].life.get(), 23);
    let checkpoint = encode_checkpoint_bytes(engine);
    *engine = decode_checkpoint_bytes(&checkpoint, engine.card_pack().clone()).unwrap();
    engine.set_execution_mode(mode);
    assert_eq!(encode_checkpoint_bytes(engine), checkpoint);
    let command = MagicCommand::ChooseDamageInterception {
        decision_id: decision.id,
        decision_revision: decision.revision,
        option: decision.options[0].id,
    };
    assert!(matches!(
        engine.submit(meta(engine, B, id + 100), command.clone()),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(encode_checkpoint_bytes(engine), checkpoint);
    let mut stale = command.clone();
    let MagicCommand::ChooseDamageInterception {
        decision_revision, ..
    } = &mut stale
    else {
        unreachable!()
    };
    decision_revision.0 += 1;
    assert!(matches!(
        engine.submit(meta(engine, A, id + 100), stale),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(encode_checkpoint_bytes(engine), checkpoint);
    let answer_meta = meta(engine, A, id);
    let outcome = submit_restoring(engine, answer_meta, command.clone(), mode);
    let after = encode_checkpoint_bytes(engine);
    let retry = engine.submit_tracked(answer_meta, command);
    assert!(retry.replayed);
    assert_eq!(retry.outcome, outcome);
    assert_eq!(encode_checkpoint_bytes(engine), after);
    outcome
}

fn run(subject: &str, shields: usize, budget: u32, mode: ExecutionMode) -> MagicEngine {
    let (mut engine, id) = ready(subject, shields);
    engine.set_execution_mode(mode);
    engine.set_work_budget(budget).unwrap();
    let resolution_meta = meta(&engine, B, id);
    let mut outcome = submit_restoring(
        &mut engine,
        resolution_meta,
        MagicCommand::PassPriority,
        mode,
    );
    assert!(engine.project(A).damage_order.is_some(), "{outcome:?}");
    for remaining in (2..=shields).rev() {
        outcome = answer(&mut engine, id, remaining, mode);
    }
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert_eq!(engine.state().root_instance().players[&A].life.get(), 35);
    let damage = engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| {
            let vizier_magic_wire::state::MagicEventKind::DamageDealt(damage) = &event.kind else {
                return None;
            };
            Some(
                damage
                    .assignments
                    .iter()
                    .flat_map(|assignment| &assignment.recipients)
                    .map(|recipient| match recipient {
                        vizier_magic_wire::state::DamageRecipient::Player { amount, .. }
                        | vizier_magic_wire::state::DamageRecipient::Object { amount, .. } => {
                            amount.get()
                        }
                    })
                    .sum::<i64>(),
            )
        })
        .collect::<Vec<_>>();
    // A fully prevented proposal still records its prevention outcome.
    let expected = [4 - i64::try_from(shields).unwrap(), 2];
    assert_eq!(damage, expected);
    decode_checkpoint_bytes(
        &encode_checkpoint_bytes(&engine),
        engine.card_pack().clone(),
    )
    .unwrap();
    engine
}

#[test]
fn life_gain_uses_prevented_damage_across_choices_and_work_slices() {
    for subject in ["Library Spell", "Library Device"] {
        for shields in [3, 4] {
            let reference = run(subject, shields, 64, ExecutionMode::Production);
            for mode in [ExecutionMode::Production, ExecutionMode::Checked] {
                let sliced = run(subject, shields, 1, mode);
                assert_eq!(sliced.state(), reference.state());
                assert_eq!(sliced.batches(), reference.batches());
            }
        }
    }
}

#[test]
fn concession_clears_pending_damage_result_evaluation() {
    for subject in ["Library Spell", "Library Device"] {
        let (mut engine, id) = ready(subject, 3);
        let outcome = engine.submit(meta(&engine, B, id), MagicCommand::PassPriority);
        assert!(engine.project(A).damage_order.is_some(), "{outcome:?}");
        let checkpoint = encode_checkpoint_bytes(&engine);
        engine = decode_checkpoint_bytes(&checkpoint, engine.card_pack().clone()).unwrap();
        let outcome = engine.submit(meta(&engine, A, id + 100), MagicCommand::Concede);
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        assert!(engine.project(A).damage_order.is_none());
        decode_checkpoint_bytes(
            &encode_checkpoint_bytes(&engine),
            engine.card_pack().clone(),
        )
        .unwrap();
    }
}
