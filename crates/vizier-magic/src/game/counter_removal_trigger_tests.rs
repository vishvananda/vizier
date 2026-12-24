use super::counter_removal_trigger::collect;
use super::test_support::Driver;
use super::{
    CHARGE_COUNTER, MINUS_ONE_MINUS_ONE_COUNTER, MagicCommandMeta, MagicEngine, MagicOutcome,
    PLUS_ONE_PLUS_ONE_COUNTER, TIME_COUNTER,
};
use crate::state::{MagicEventKind, ObjectReference, ObjectRole, RuleTag, RulesSource, ZoneKind};
use crate::{CardPack, PuzzleCard, PuzzleSetup};
use vizier_core::{ActorId, CheckedI64, ClientCommandId, MatchId, ObjectId, PlayerId};

fn vanishing_pack() -> CardPack {
    CardPack::from_json_lines(r#"{"oracle_id":"00000000-0000-4000-8000-000000006263","name":"Generic Vanishing Subject","layout":"normal","type_line":"Creature","power":"2","toughness":"3","oracle_text":"Vanishing","keywords":["Vanishing"]}"#).unwrap()
}

fn setup_many(count: usize) -> (MagicEngine, Vec<ObjectId>) {
    setup_with_pack(vanishing_pack(), count)
}

fn setup_with_pack(pack: CardPack, count: usize) -> (MagicEngine, Vec<ObjectId>) {
    let definition = pack.id_for_name("Generic Vanishing Subject").unwrap();
    let engine = MagicEngine::new_puzzle(
        MatchId([63; 16]),
        [63; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: (0..count)
                .map(|index| PuzzleCard {
                    definition,
                    owner: PlayerId(1 + u32::try_from(index % 2).unwrap()),
                    zone: ZoneKind::Battlefield,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                })
                .collect(),
        },
    )
    .unwrap();
    let sources = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    (engine, sources)
}

fn setup() -> (MagicEngine, ObjectId) {
    let (engine, sources) = setup_many(1);
    (engine, sources[0])
}

fn event(
    engine: &MagicEngine,
    source: ObjectId,
    kind: crate::state::CounterKindId,
    before: i64,
    after: i64,
) -> crate::state::CommittedEvent {
    crate::state::CommittedEvent {
        sequence: engine.state.next_event,
        provenance: crate::state::EventProvenance {
            source: RulesSource::Rule(RuleTag(70263)),
            cause: crate::state::CauseRef::Rule(RuleTag(70263)),
            parent: None,
            transaction: engine.state.next_transaction,
        },
        visibility: crate::state::VisibilityScope::Public,
        kind: MagicEventKind::ObjectCounterChanged {
            object: source,
            kind,
            before: CheckedI64::new(before),
            after: CheckedI64::new(after),
            by: None,
        },
    }
}

pub(crate) fn last_removal_requires_matching_counter_ability_and_positive_transition() {
    let (mut engine, source) = setup();
    let mut observed = Vec::new();
    for (kind, before, after) in [
        (TIME_COUNTER, 0, 0),
        (TIME_COUNTER, 0, 1),
        (TIME_COUNTER, 2, 1),
        (CHARGE_COUNTER, 1, 0),
    ] {
        collect(
            engine.rules_query(),
            &event(&engine, source, kind, before, after),
            &mut observed,
        )
        .unwrap();
    }
    assert!(observed.is_empty());
    collect(
        engine.rules_query(),
        &event(&engine, source, TIME_COUNTER, 3, 0),
        &mut observed,
    )
    .unwrap();
    assert_eq!(
        observed.len(),
        1,
        "removal of several counters at once triggers once"
    );
    assert_eq!(observed[0].source, ObjectReference::Live(source));
    assert_eq!(observed[0].controller, PlayerId(1));
    assert!(observed[0].captured.is_empty());
    if let ObjectRole::Permanent(permanent) =
        &mut engine.state.objects_mut().get_mut(source).unwrap().role
    {
        permanent.phased_out = true;
    }
    collect(
        engine.rules_query(),
        &event(&engine, source, TIME_COUNTER, 1, 0),
        &mut observed,
    )
    .unwrap();
    assert_eq!(
        observed.len(),
        1,
        "phased-out abilities do not observe events"
    );
}

pub(crate) fn last_removal_is_separate_and_survives_readded_counter_and_checkpoint() {
    let (mut engine, source) = setup();
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(1),
        actor: ActorId(101),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::Player,
    };
    let change = |before, after| MagicEventKind::ObjectCounterChanged {
        object: source,
        kind: TIME_COUNTER,
        before: CheckedI64::new(before),
        after: CheckedI64::new(after),
        by: None,
    };
    // Set up the counters through the same reducer used by real spells.
    assert!(matches!(
        engine.commit_plan(
            meta,
            RulesSource::Rule(RuleTag(70263)),
            super::command::BoundaryPlan {
                reveal_grants: Vec::new(),
                before: vec![change(0, 2), change(2, 0), change(0, 1)],
                ..super::command::BoundaryPlan::default()
            }
        ),
        MagicOutcome::Committed(_)
    ));
    assert!(
        engine.state.active_object(source).is_some(),
        "sacrifice waits on the stack"
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Stack, None))
            .len(),
        1
    );
    assert_eq!(
        engine.state.active_object(source).unwrap().counters[&TIME_COUNTER].get(),
        1
    );
    let mut driver = Driver::new();
    driver.next_command = 2;
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    assert!(
        engine.state.active_object(source).is_none(),
        "a new counter does not cancel sacrifice"
    );
    let graveyard = engine.location(ZoneKind::Graveyard, Some(PlayerId(1)));
    assert_eq!(engine.objects_in(graveyard).len(), 1);
    driver.checkpoint(&engine);
}

fn commit_boundary(
    engine: &mut MagicEngine,
    command: u64,
    plan: super::command::BoundaryPlan,
) -> crate::state::CommittedBatch {
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(command),
        actor: ActorId(101),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::Player,
    };
    let outcome = engine.commit_plan(meta, RulesSource::Rule(RuleTag(70263)), plan);
    let MagicOutcome::Committed(batch) = outcome else {
        panic!("fixture boundary failed: {outcome:?}");
    };
    batch
}

#[test]
fn counter_cancellation_observes_only_the_surviving_source() {
    use vizier_content_magic::{CounterKind, TriggerEventKind};

    // No printed ability observes the last removal of an opposing counter.
    // Give the existing typed observer that counter kind to test CR 603.10.
    let original = vanishing_pack();
    let mut catalog = original.catalog().clone();
    let trigger = (&mut catalog.abilities)
        .into_iter()
        .filter_map(|ability| ability.trigger.as_mut())
        .find(|trigger| trigger.event == TriggerEventKind::LastCounterRemoved(CounterKind::Time))
        .expect("last-counter observer");
    trigger.event = TriggerEventKind::LastCounterRemoved(CounterKind::PlusOnePlusOne);
    let hash = catalog.canonical_hash();
    let pack = CardPack::from_compiled_catalog(catalog, original.ruleset().clone(), hash).unwrap();
    let (mut engine, sources) = setup_with_pack(pack, 2);
    let [live, dies] = [sources[0], sources[1]];
    let batch = commit_boundary(
        &mut engine,
        1,
        super::command::BoundaryPlan {
            reveal_grants: Vec::new(),
            before: [
                (live, PLUS_ONE_PLUS_ONE_COUNTER, 1),
                (live, MINUS_ONE_MINUS_ONE_COUNTER, 1),
                (dies, PLUS_ONE_PLUS_ONE_COUNTER, 1),
                (dies, MINUS_ONE_MINUS_ONE_COUNTER, 4),
            ]
            .into_iter()
            .map(
                |(object, kind, count)| MagicEventKind::ObjectCounterChanged {
                    object,
                    kind,
                    before: CheckedI64::ZERO,
                    after: count.into(),
                    by: None,
                },
            )
            .collect(),
            ..super::command::BoundaryPlan::default()
        },
    );
    let counters = &engine.state.active_object(live).unwrap().counters;
    assert!(!counters.contains_key(&PLUS_ONE_PLUS_ONE_COUNTER));
    assert!(!counters.contains_key(&MINUS_ONE_MINUS_ONE_COUNTER));
    assert!(engine.state.active_object(dies).is_none());
    let rule_events = batch.events.iter().filter(|event| {
        event.provenance.source == RulesSource::Rule(super::state_based::STATE_BASED_RULE)
    });
    let transition = rule_events
        .clone()
        .filter_map(|event| match &event.kind {
            MagicEventKind::ZoneChanged(batch) => Some(&batch.transitions),
            _ => None,
        })
        .flatten()
        .find(|transition| transition.old_object == dies)
        .expect("the state-based departure");
    let old_counters = &transition.last_known.object.counters;
    assert_eq!(old_counters[&PLUS_ONE_PLUS_ONE_COUNTER].get(), 1);
    assert_eq!(old_counters[&MINUS_ONE_MINUS_ONE_COUNTER].get(), 4);
    assert!(!rule_events.clone().any(|event| matches!(
        event.kind,
        MagicEventKind::ObjectCounterChanged { object, .. } if object == dies
    )));
    let stack = engine.objects_in(engine.location(ZoneKind::Stack, None));
    assert_eq!(stack.len(), 1);
    assert!(matches!(
        &engine.state.active_object(stack[0]).unwrap().role,
        ObjectRole::StackAbility(ability) if ability.source == ObjectReference::Live(live)
    ));
    let mut driver = Driver::new();
    driver.next_command = 2;
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    assert!(engine.state.active_object(live).is_none());
}

#[test]
fn concurrent_last_counter_triggers_do_not_sacrifice_a_reentered_source() {
    let (mut engine, sources) = setup_many(2);
    let changes = sources
        .iter()
        .flat_map(|&object| {
            [(0, 1), (1, 0)].map(|(before, after)| MagicEventKind::ObjectCounterChanged {
                object,
                kind: TIME_COUNTER,
                before: CheckedI64::new(before),
                after: CheckedI64::new(after),
                by: None,
            })
        })
        .collect();
    commit_boundary(
        &mut engine,
        1,
        super::command::BoundaryPlan {
            reveal_grants: Vec::new(),
            before: changes,
            ..super::command::BoundaryPlan::default()
        },
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Stack, None))
            .len(),
        2
    );
    let hand = engine.location(ZoneKind::Hand, Some(PlayerId(1)));
    let leave = super::zone_move::plan(
        &engine,
        &crate::state::TargetRef::Object(sources[0]),
        hand,
        PlayerId(1),
    )
    .unwrap()
    .unwrap();
    commit_boundary(
        &mut engine,
        3,
        super::command::BoundaryPlan {
            reveal_grants: Vec::new(),
            zone_change_batches: vec![vec![leave]],
            ..super::command::BoundaryPlan::default()
        },
    );
    let departed = engine.objects_in(hand)[0];
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let enter = super::zone_move::plan(
        &engine,
        &crate::state::TargetRef::Object(departed),
        battlefield,
        PlayerId(1),
    )
    .unwrap()
    .unwrap();
    commit_boundary(
        &mut engine,
        4,
        super::command::BoundaryPlan {
            reveal_grants: Vec::new(),
            zone_change_batches: vec![vec![enter]],
            ..super::command::BoundaryPlan::default()
        },
    );
    let returned = engine
        .objects_in(battlefield)
        .iter()
        .copied()
        .find(|id| *id != sources[1])
        .unwrap();
    assert_ne!(returned, sources[0]);
    let mut observed = Vec::new();
    collect(
        engine.rules_query(),
        &event(&engine, sources[0], TIME_COUNTER, 1, 0),
        &mut observed,
    )
    .unwrap();
    assert!(
        observed.is_empty(),
        "a retired incarnation cannot observe removal"
    );
    let mut driver = Driver::new();
    driver.next_command = 5;
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    driver.resolve(&mut engine);
    assert!(
        engine.state.active_object(returned).is_some(),
        "old sacrifice cannot follow the physical card"
    );
    assert!(
        engine.state.active_object(sources[1]).is_none(),
        "the concurrent live source is sacrificed"
    );
    driver.checkpoint(&engine);
}
