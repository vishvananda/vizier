use super::*;
use vizier_magic::{ExecutionMode, InFlightStage};

fn restore(engine: &mut MagicEngine, mode: ExecutionMode) {
    let bytes = encode_checkpoint_bytes(engine);
    *engine = decode_checkpoint_bytes(&bytes, engine.card_pack().clone())
        .expect("pending request restores and audit-replays");
    engine.set_execution_mode(mode);
    assert_eq!(encode_checkpoint_bytes(engine), bytes);
}

fn answer(
    engine: &mut MagicEngine,
    reference: &mut MagicEngine,
    meta: vizier_magic::MagicCommandMeta,
    command: MagicCommand,
    mode: ExecutionMode,
) -> usize {
    restore(engine, mode);
    let expected = reference.submit(meta, command.clone());
    let before = engine.state().clone();
    let batches = engine.batches().to_vec();
    let mut outcome = engine.submit_tracked(meta, command.clone()).outcome;
    let mut restored_slices = 0;
    while let MagicOutcome::WorkYield(_) = outcome {
        let record = engine.serialization_record();
        let work = record.boundary_work.as_ref().unwrap();
        if let Some(retained) = &work.evaluation {
            assert!(work.completed_slices <= retained.initial_remaining_work + 1);
        }
        assert_eq!(engine.state(), &before);
        assert_eq!(engine.batches(), batches);
        restore(engine, mode);
        let bytes = encode_checkpoint_bytes(engine);
        let retry = engine.submit_tracked(meta, command.clone());
        assert!(retry.replayed);
        assert_eq!(retry.outcome, outcome);
        assert_eq!(encode_checkpoint_bytes(engine), bytes);
        outcome = engine.resume_work_tracked().unwrap().outcome;
        restored_slices += 1;
    }
    assert_eq!(outcome, expected);
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_)
                | MagicOutcome::SuspendedObjectChoice(_)
                | MagicOutcome::SuspendedComponent(_)
        ),
        "{outcome:?}"
    );
    assert_eq!(engine.state(), reference.state());
    assert_eq!(engine.batches(), reference.batches());
    let bytes = encode_checkpoint_bytes(engine);
    let retry = engine.submit_tracked(meta, command);
    assert!(retry.replayed);
    assert_eq!(retry.outcome, outcome);
    assert_eq!(encode_checkpoint_bytes(engine), bytes);
    restore(engine, mode);
    restored_slices
}

fn partial_discard(mode: ExecutionMode) {
    let (mut engine, next, _) = departure::ready_with_pack(discard::discard_pack(false));
    let mut reference = engine.clone();
    engine.set_work_budget(4).unwrap();
    let first = engine.pending_object_choice_decision().unwrap();
    assert_eq!(first.candidates.len(), 4);
    let selected = first.candidates[0];
    let meta = player_meta(&engine, PlayerId(1), next - 1);
    let first_command = first.choose(selected).unwrap();
    answer(
        &mut engine,
        &mut reference,
        meta,
        first_command.clone(),
        mode,
    );
    let stale = engine.pending_object_choice_decision().unwrap();
    let stale_command = stale.choose(stale.candidates[0]).unwrap();
    let concession = player_meta(&engine, PlayerId(3), next);
    answer(
        &mut engine,
        &mut reference,
        concession,
        MagicCommand::Concede,
        mode,
    );
    let cursor = engine.serialization_record().in_flight.unwrap();
    let InFlightStage::ObjectChoice { chosen, candidates } = cursor.stage else {
        panic!("same partial discard request");
    };
    assert_eq!(chosen, vec![selected]);
    assert_eq!(candidates, stale.candidates);
    let bytes = encode_checkpoint_bytes(&engine);
    assert!(matches!(
        engine.submit(meta, stale_command),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(encode_checkpoint_bytes(&engine), bytes);
    let retry = engine.submit_tracked(meta, first_command);
    assert!(retry.replayed);
    assert_eq!(retry.outcome, MagicOutcome::DecisionAborted);
    assert_eq!(encode_checkpoint_bytes(&engine), bytes);
    assert!(engine.project(PlayerId(2)).object_choice.is_none());
    let mut discarded = vec![selected];
    let mut restored_slices = 0;
    for _ in 0..2 {
        let decision = engine.pending_object_choice_decision().unwrap();
        let card = decision.candidates[0];
        discarded.push(card);
        let meta = player_meta(&engine, PlayerId(1), next);
        restored_slices += answer(
            &mut engine,
            &mut reference,
            meta,
            decision.choose(card).unwrap(),
            mode,
        );
    }
    assert!(
        restored_slices > 0,
        "restore unfinished work after the retained discard answers"
    );
    assert!(engine.serialization_record().in_flight.is_none());
    assert_eq!(
        engine.state().root_instance().players[&PlayerId(1)]
            .life
            .get(),
        50
    );
    let mut moved = engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| match &event.kind {
            MagicEventKind::ZoneChanged(batch) => Some(&batch.transitions),
            _ => None,
        })
        .flatten()
        .filter(|transition| {
            matches!(
                transition.reason,
                vizier_magic::state::ZoneMoveReason::Discard(_)
            )
        })
        .map(|transition| transition.old_object)
        .collect::<Vec<_>>();
    moved.sort_unstable();
    discarded.sort_unstable();
    assert_eq!(
        moved, discarded,
        "each selected incarnation is discarded exactly once"
    );
}

fn draw_replacement(mode: ExecutionMode, outside: bool) {
    let (mut engine, _, next) = draw_replacements::setup_for_players(
        ExecutionMode::Production,
        outside,
        &[PlayerId(1), PlayerId(2), PlayerId(3)],
        |_| {},
    );
    let mut reference = engine.clone();
    engine.set_work_budget(2).unwrap();
    let choice = engine.pending_object_group_decision().unwrap();
    let selected = choice.candidates[1];
    let meta = player_meta(&engine, PlayerId(1), next);
    answer(
        &mut engine,
        &mut reference,
        meta,
        choice.choose(vec![selected]).unwrap(),
        mode,
    );
    let saved = engine.serialization_record().in_flight.unwrap();
    assert_eq!(saved.object_group_selections.len(), usize::from(outside));
    let command = if outside {
        component_command(&engine)
    } else {
        let decision = engine.pending_discard_placement_decision().unwrap();
        decision.choose(decision.cards.clone()).unwrap()
    };
    let concession = player_meta(&engine, PlayerId(3), next + 1);
    answer(
        &mut engine,
        &mut reference,
        concession,
        MagicCommand::Concede,
        mode,
    );
    let refreshed = engine.serialization_record().in_flight.unwrap();
    assert_eq!(refreshed.stage, saved.stage);
    assert_eq!(
        refreshed.object_group_selections,
        saved.object_group_selections
    );
    assert_eq!(refreshed.evaluation, saved.evaluation);
    assert_eq!(
        engine.state().root_instance().players[&PlayerId(1)]
            .life
            .get(),
        21
    );
    let bytes = encode_checkpoint_bytes(&engine);
    assert!(matches!(
        engine.submit(meta, command),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(encode_checkpoint_bytes(&engine), bytes);
    assert!(engine.project(PlayerId(2)).component.is_none());
    let command = if outside {
        component_command(&engine)
    } else {
        let decision = engine.pending_discard_placement_decision().unwrap();
        decision.choose(decision.cards.clone()).unwrap()
    };
    let meta = player_meta(&engine, PlayerId(1), next + 1);
    answer(&mut engine, &mut reference, meta, command, mode);
    assert!(engine.serialization_record().in_flight.is_none());
    assert_eq!(
        engine.state().root_instance().players[&PlayerId(1)]
            .life
            .get(),
        24
    );
}

fn component_command(engine: &MagicEngine) -> MagicCommand {
    let cursor = engine.serialization_record().in_flight.unwrap();
    let InFlightStage::ComponentChoice { candidates, .. } = cursor.stage else {
        panic!("outside-card choice");
    };
    MagicCommand::ChooseComponent {
        decision_id: cursor.decision,
        decision_revision: cursor.decision_revision,
        component: candidates[1],
    }
}

#[test]
fn evaluated_partial_discard_survives_departure() {
    partial_discard(ExecutionMode::Production);
}

#[test]
fn checked_evaluated_partial_discard_survives_departure() {
    partial_discard(ExecutionMode::Checked);
}

#[test]
fn evaluated_draw_replacement_answers_survive_departure() {
    draw_replacement(ExecutionMode::Production, true);
}

#[test]
fn checked_evaluated_draw_replacement_answers_survive_departure() {
    draw_replacement(ExecutionMode::Checked, true);
}

#[test]
fn evaluated_post_draw_discard_survives_departure() {
    draw_replacement(ExecutionMode::Production, false);
}

#[test]
fn checked_evaluated_post_draw_discard_survives_departure() {
    draw_replacement(ExecutionMode::Checked, false);
}
