use super::*;

#[test]
fn trigger_order_answer_yields_before_priority_and_keeps_its_receipt_owner() {
    let mut engine = engine(CARDS);
    let mut command = 1;
    cast(&mut engine, &mut command, PlayerId(1));
    reach_order(&mut engine, &mut command);
    let pending = engine.pending_trigger_order_decision().unwrap();
    let answer = pending.choose(pending.candidates.clone()).unwrap();
    let meta = answer_meta(&engine, pending.player);
    let owner = engine.in_flight.as_ref().unwrap().meta;
    let mut uninterrupted = engine.clone();
    let expected = uninterrupted.submit(meta, answer.clone());
    committed(&expected);
    engine.set_work_budget(1).unwrap();
    let before = engine.state.clone();
    let first = engine.submit_tracked(meta, answer.clone());
    assert!(
        matches!(first.outcome, MagicOutcome::WorkYield(_)),
        "{first:?}"
    );
    assert_eq!(first.receipt_identity, (owner.actor, owner.command_id));
    assert_eq!(
        engine.state, before,
        "placement is private until the recheck finishes"
    );
    assert!(
        engine.in_flight.is_none(),
        "the answered cursor must be consumed"
    );
    let mut restored =
        MagicEngine::from_serialization_record(engine.pack.clone(), engine.serialization_record())
            .expect("restore post-placement work owned by the original pass");
    let retry = restored.submit_tracked(meta, answer.clone());
    assert!(retry.replayed);
    assert_eq!(retry.outcome, first.outcome);
    let result = restored.resume_work_tracked().unwrap();
    assert_eq!(result.receipt_identity, first.receipt_identity);
    assert_eq!(result.outcome, expected);
    assert_eq!(restored.state, uninterrupted.state);
    assert_eq!(restored.batches(), uninterrupted.batches());
    assert_eq!(restored.stack_objects().len(), 2);
    assert!(restored.active_flow().pending_triggers.is_empty());
    assert!(restored.submit_tracked(meta, answer).replayed);
}

#[test]
fn resumed_placement_finishes_before_applying_new_state_based_actions() {
    let mut engine = engine(CARDS);
    let mut command = 1;
    let source = cast(&mut engine, &mut command, PlayerId(1));
    reach_order(&mut engine, &mut command);
    let pending = engine.pending_trigger_order_decision().unwrap();
    let order = super::super::super::trigger_placement::ordered_event(
        &engine.state,
        pending.player,
        &pending.candidates,
    )
    .unwrap();
    let ObjectRole::Permanent(permanent) = &engine.state.objects().get(source).unwrap().role else {
        panic!("source permanent");
    };
    let before = permanent.damage.clone();
    let mut after = before.clone();
    after.marked = 4_i64.into();
    // Model a placement choice changing the battlefield: the next SBA must
    // wait until this APNAP placement pass is completely on the stack.
    engine.in_flight = None;
    let outcome = engine.commit(
        meta(&engine, pending.player, command),
        RulesSource::Rule(RuleTag(603)),
        vec![
            MagicEventKind::DamageChanged {
                object: source,
                before,
                after,
            },
            order,
        ],
    );
    let MagicOutcome::Committed(batch) = outcome else {
        panic!("{outcome:?}");
    };
    let placed: Vec<_> = batch
        .events
        .iter()
        .enumerate()
        .filter_map(|(index, event)| {
            matches!(&event.kind, MagicEventKind::ObjectCreated { object, .. }
            if matches!(object.role, ObjectRole::StackAbility(_)))
            .then_some(index)
        })
        .collect();
    let death = batch
        .events
        .iter()
        .position(|event| matches!(event.kind, MagicEventKind::ZoneChanged(_)))
        .unwrap();
    assert_eq!(placed.len(), 2);
    assert!(
        placed.iter().all(|index| *index < death),
        "the entire pass precedes the SBA"
    );
    assert_eq!(engine.stack_objects().len(), 2);
    assert!(engine.state.objects().get(source).is_none());
}
