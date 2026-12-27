//! Independent roots distinguish a capture's counter time from the current one.
use super::{BEARS, FOREST, SUPPORTED, truth};
use crate::game::test_support;
use crate::state::{
    CauseRef, CopyState, CounterKindId, EventTransaction, LastKnownId, MagicEventKind,
    ObjectReference, RuleTag, RulesSource,
};
use crate::{CommandOrigin, MagicEngine, MagicOutcome, SemanticTimestamp, SimulationError};
use vizier_core::{ActorId, ClientCommandId, MatchId, ObjectId, PlayerId};

const DREADMAW: &str = "08c7db90-c0cf-4482-b7ee-bb033e5996d2";
const TRAMPLE: CounterKindId = crate::game::counter_kind::TRAMPLE_COUNTER;
const SOURCE: RulesSource = RulesSource::Rule(RuleTag(104));

fn commit(engine: &mut MagicEngine, mutations: Vec<MagicEventKind>) {
    let meta = crate::MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(engine.state.revision.0 + 1000),
        actor: ActorId(1),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: CommandOrigin::System,
    };
    let outcome = engine.commit(meta, SOURCE, mutations);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn retain_counter_time(engine: &mut MagicEngine, template: ObjectId, copy: ObjectId) {
    let id = LastKnownId::from_index(u32::try_from(engine.state.last_known.len()).unwrap());
    let snapshot = crate::state::capture_object_information(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        engine.rules_query().object(template).unwrap(),
        engine.state.next_event,
        id,
    )
    .unwrap();
    let copiable = crate::state::derive_copiable_values(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        template,
    )
    .unwrap();
    let established_at = engine.state.next_timestamp;
    commit(
        engine,
        vec![
            MagicEventKind::ObjectInformationCaptured(Box::new(snapshot)),
            MagicEventKind::CopyStateChanged {
                object: copy,
                before: None,
                after: Some(Box::new(CopyState {
                    copiable,
                    copied_from: ObjectReference::LastKnown(id),
                    creator: None,
                    established_at,
                    beneath: Vec::new(),
                    other_face: None,
                    other_face_nonmodal: false,
                })),
            },
        ],
    );
}

fn trample(template: ObjectId, before: i64, after: i64) -> MagicEventKind {
    MagicEventKind::ObjectCounterChanged {
        object: template,
        kind: TRAMPLE,
        before: before.into(),
        after: after.into(),
        by: None,
    }
}

#[test]
fn keyword_counter_times_survive_live_capture_reconstruction_and_undo() {
    let rows = SUPPORTED
        .lines()
        .filter(|line| line.contains(BEARS) || line.contains(FOREST) || line.contains(DREADMAW))
        .collect::<Vec<_>>()
        .join("\n");
    let (mut engine, _, _, objects, _) =
        test_support::setup_battlefield(MatchId([192; 16]), &rows, &[BEARS, FOREST, DREADMAW], &[]);
    let [template, earlier_copy, later_copy] = objects.as_slice() else {
        panic!("three permanent witnesses");
    };
    let template = *template;
    commit(&mut engine, vec![trample(template, 0, 1)]);
    retain_counter_time(&mut engine, template, *earlier_copy);
    let refreshed = engine.state.next_timestamp;
    commit(&mut engine, vec![trample(template, 1, 2)]);
    commit(&mut engine, vec![trample(template, 2, 1)]);
    retain_counter_time(&mut engine, template, *later_copy);
    assert_eq!(
        engine
            .state
            .objects()
            .get(template)
            .unwrap()
            .keyword_counter_stamps
            .as_deref()
            .unwrap()[&TRAMPLE],
        refreshed
    );

    let viewer = PlayerId(1);
    let graph = engine.semantic_reference_graph(viewer).unwrap();
    let row = graph
        .battlefield
        .iter()
        .find(|row| row.counters.contains_key(&TRAMPLE))
        .unwrap();
    let captured = graph
        .snapshots
        .iter()
        .filter(|capture| capture.counters.contains_key(&TRAMPLE))
        .collect::<Vec<_>>();
    let [first, second] = captured.as_slice() else {
        panic!("two retains of the same object's counters");
    };
    let first_stamp = first.keyword_counter_stamps.as_deref().unwrap()[&TRAMPLE];
    let second_stamp = second.keyword_counter_stamps.as_deref().unwrap()[&TRAMPLE];
    assert_eq!(first.counters, second.counters);
    assert_ne!(first_stamp, second_stamp);
    let rank = |stamp| {
        graph
            .history
            .timestamps
            .iter()
            .position(|anchor| *anchor == stamp)
            .unwrap()
    };
    assert_eq!(
        rank(row.keyword_counter_stamps.as_deref().unwrap()[&TRAMPLE]),
        rank(first_stamp).max(rank(second_stamp))
    );
    assert!(
        captured.iter().all(|capture| {
            capture.incarnation == crate::SemanticIncarnation::Present(row.handle)
        })
    );
    let mut hypothesis = truth(&engine, &graph);
    hypothesis.successors.clear();
    let root = MagicEngine::from_semantic_graph(
        MatchId([193; 16]),
        [193; 32],
        engine.pack.clone(),
        &graph,
        &hypothesis,
    )
    .unwrap();
    assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);

    let mut bad = graph.clone();
    bad.battlefield
        .iter_mut()
        .find(|candidate| candidate.handle == row.handle)
        .unwrap()
        .keyword_counter_stamps
        .as_deref_mut()
        .unwrap()
        .insert(TRAMPLE, SemanticTimestamp(u64::MAX));
    assert!(matches!(
        MagicEngine::from_semantic_graph(
            MatchId([194; 16]),
            [194; 32],
            engine.pack.clone(),
            &bad,
            &hypothesis,
        ),
        Err(SimulationError::InvalidObservation)
    ));

    let before = engine.state.clone();
    {
        let mut transaction = EventTransaction::new(&mut engine.state, 8);
        let event = crate::game::command::boundary_event(
            transaction.state(),
            SOURCE,
            CauseRef::Rule(RuleTag(104)),
            None,
            trample(template, 1, 2),
        );
        transaction.stage(&event).unwrap();
        assert_ne!(
            transaction
                .state()
                .objects()
                .get(template)
                .unwrap()
                .keyword_counter_stamps,
            before
                .objects()
                .get(template)
                .unwrap()
                .keyword_counter_stamps
        );
    }
    assert_eq!(engine.state, before);

    commit(&mut engine, vec![trample(template, 1, 0)]);
    let live = engine.state.objects().get(template).unwrap();
    assert!(!live.counters.contains_key(&TRAMPLE));
    assert!(live.keyword_counter_stamps.is_none());
}
