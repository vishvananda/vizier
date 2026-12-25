//! Delayed controller-change triggers, exercised through compiled Oracle text.
//!
//! The engine observes loss of control when another player takes the object,
//! the control effect expires, or the watched permanent leaves the battlefield.

use vizier_core::{MatchId, ObjectId, PlayerId};

use super::{committed, meta, object_in};
use crate::state::{MagicEventKind, PriorityState, RuleTag, RulesSource, StepKind, ZoneKind};
use crate::{CardPack, MagicEngine};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const BORROWER: &str = "00000000-0000-4000-8000-000000009836";
const TARGET: &str = "00000000-0000-4000-8000-000000009837";
const CONTROL_DEVICE: &str = "00000000-0000-4000-8000-000000009838";
const TARGET_TWO: &str = "00000000-0000-4000-8000-000000009839";

struct Fixture {
    engine: MagicEngine,
    borrower: ObjectId,
    borrower_two: ObjectId,
    target: ObjectId,
    target_two: ObjectId,
    control_device: ObjectId,
}

pub(super) fn assert_controller_change_trigger_lifecycle() {
    assert_opponent_taking_control_fires_the_trigger();
    assert_expiring_control_effect_fires_the_trigger();
    assert_departed_permanent_retires_its_watcher();
    assert_concurrent_watchers_follow_exact_incarnations();
}

/// Independent delayed abilities must keep their captures separate, and a
/// permanent that leaves and returns must not inherit the departed object's
/// watcher merely because it came from the same card component.
fn assert_concurrent_watchers_follow_exact_incarnations() {
    let Fixture {
        mut engine,
        borrower,
        borrower_two,
        target,
        target_two,
        control_device,
    } = fixture();

    activate_targeted_ability(&mut engine, A, borrower, target);
    activate_targeted_ability(&mut engine, A, borrower_two, target_two);
    for label in [
        "resolve second 1",
        "resolve second 2",
        "resolve first 1",
        "resolve first 2",
    ] {
        pass(&mut engine, label);
    }
    assert_eq!(delayed_trigger_count(&engine), 2);
    assert_eq!(engine.controller(target), Some(A));
    assert_eq!(engine.controller(target_two), Some(A));

    let returned = move_to_zone(&mut engine, target, ZoneKind::Exile, A);
    assert_eq!(delayed_trigger_count(&engine), 1);
    assert_eq!(engine.stack_objects().len(), 1);
    let returned = move_to_zone(&mut engine, returned, ZoneKind::Battlefield, B);
    assert_ne!(
        returned, target,
        "re-entry creates a new object incarnation"
    );
    assert_eq!(delayed_trigger_count(&engine), 1);
    pass(&mut engine, "resolve departed target's trigger 1");
    pass(&mut engine, "resolve departed target's trigger 2");
    assert!(engine.stack_objects().is_empty());
    assert!(!tapped(&engine, returned));

    pass(&mut engine, "give B priority");
    activate_targeted_ability(&mut engine, B, control_device, target_two);
    pass(&mut engine, "resolve remaining control change 1");
    pass(&mut engine, "resolve remaining control change 2");
    pass(&mut engine, "resolve remaining trigger 1");
    pass(&mut engine, "resolve remaining trigger 2");
    assert!(tapped(&engine, target_two));
    assert!(!tapped(&engine, returned));
    assert_eq!(delayed_trigger_count(&engine), 0);
}

/// The one-shot watcher observes departure and retires once it triggers.
fn assert_departed_permanent_retires_its_watcher() {
    let Fixture {
        mut engine,
        borrower,
        target,
        ..
    } = fixture();

    activate_targeted_ability(&mut engine, A, borrower, target);
    pass(&mut engine, "resolve borrow 1");
    pass(&mut engine, "resolve borrow 2");
    assert!(
        delayed_trigger_count(&engine) == 1,
        "the borrow registers one watcher"
    );

    exile(&mut engine, target);
    assert_eq!(
        delayed_trigger_count(&engine),
        0,
        "a departed permanent retires its controller-change watcher"
    );
    assert_eq!(engine.stack_objects().len(), 1);
}

#[test]
fn controller_subscriptions_survive_rollback_and_stay_on_their_own_fork() {
    let Fixture {
        mut engine,
        borrower,
        target,
        ..
    } = fixture();
    engine.set_execution_mode(super::ExecutionMode::Checked);
    let subscriptions = |engine: &MagicEngine| {
        engine.state.delayed_trigger_candidates(
            engine.state.root_game,
            crate::game::schedule::CATALOG_CONTROLLER_CHANGE_SCHEDULE,
        )
    };
    // Populate the index before the effect exists, then exercise creation.
    assert!(subscriptions(&engine).is_empty());
    activate_targeted_ability(&mut engine, A, borrower, target);
    pass(&mut engine, "resolve borrow 1");
    pass(&mut engine, "resolve borrow 2");
    let ids = subscriptions(&engine);
    assert_eq!(ids.len(), 1);
    let mut fork = engine.clone();

    let removal = MagicEventKind::EffectRemoved {
        effect: ids[0],
        before: Box::new(engine.state.effects().get(ids[0]).unwrap().clone()),
    };
    let prior = engine.state.clone();
    let outcome = engine.commit(
        meta(&engine, A, engine.state.revision.0 + 1),
        RulesSource::Rule(RuleTag(997)),
        vec![removal.clone(), removal],
    );
    assert!(
        matches!(outcome, crate::MagicOutcome::Faulted(_)),
        "{outcome:?}"
    );
    assert_eq!(engine.state, prior);
    assert_eq!(subscriptions(&engine), ids);

    exile(&mut fork, target);
    assert!(subscriptions(&fork).is_empty());
    assert_eq!(fork.stack_objects().len(), 1);
    assert_eq!(subscriptions(&engine), ids);
    assert_eq!(delayed_trigger_count(&engine), 1);
}

fn delayed_trigger_count(engine: &MagicEngine) -> usize {
    engine
        .rules_query()
        .effects()
        .filter(|(_, effect)| matches!(&effect.kind, crate::state::EffectKind::DelayedTrigger(_)))
        .count()
}

fn exile(engine: &mut MagicEngine, object: ObjectId) {
    move_to_zone(engine, object, ZoneKind::Exile, A);
}

fn move_to_zone(
    engine: &mut MagicEngine,
    object: ObjectId,
    zone: ZoneKind,
    controller: PlayerId,
) -> ObjectId {
    let request = super::super::zone_move::plan(
        &*engine,
        &crate::state::TargetRef::Object(object),
        engine.location(zone, None),
        controller,
    )
    .unwrap()
    .unwrap();
    let batch = engine.zone_batch(&[request]).unwrap();
    let successor = batch.transitions[0].successors[0].object.id;
    let mut exile_meta = meta(engine, A, engine.state.revision.0 + 1);
    exile_meta.origin = crate::CommandOrigin::System;
    committed(&engine.commit(
        exile_meta,
        RulesSource::Rule(RuleTag(997)),
        vec![MagicEventKind::ZoneChanged(batch)],
    ));
    successor
}

/// Another player gaining control is a loss of control for the borrower.
fn assert_opponent_taking_control_fires_the_trigger() {
    let Fixture {
        mut engine,
        borrower,
        target,
        control_device,
        ..
    } = fixture();

    activate_targeted_ability(&mut engine, A, borrower, target);
    pass(&mut engine, "resolve borrow 1");
    pass(&mut engine, "resolve borrow 2");
    assert_eq!(engine.controller(target), Some(A));
    assert!(!tapped(&engine, target), "the ability untaps its target");

    pass(&mut engine, "give B priority");
    activate_targeted_ability(&mut engine, B, control_device, target);
    pass(&mut engine, "resolve thief 1");
    pass(&mut engine, "resolve thief 2");
    assert_eq!(engine.controller(target), Some(B));
    pass(&mut engine, "resolve trigger 1");
    pass(&mut engine, "resolve trigger 2");
    assert!(tapped(&engine, target), "losing control taps the artifact");
    assert!(
        !engine
            .rules_query()
            .effects()
            .any(|(_, effect)| matches!(&effect.kind, crate::state::EffectKind::DelayedTrigger(_))),
        "a delayed ability triggers only once and then retires"
    );
}

/// The until-end-of-turn control effect expiring is also a loss of control, so
/// the delayed ability must outlive the effect it watches. Registering it for
/// the same duration made both end together and the trigger never fired.
fn assert_expiring_control_effect_fires_the_trigger() {
    let Fixture {
        mut engine,
        borrower,
        target,
        ..
    } = fixture();

    activate_targeted_ability(&mut engine, A, borrower, target);
    pass(&mut engine, "resolve borrow 1");
    pass(&mut engine, "resolve borrow 2");
    assert_eq!(engine.controller(target), Some(A));
    assert!(!tapped(&engine, target), "the ability untaps its target");

    let tapped_by_the_trigger = end_turn_and_resolve_triggers(&mut engine, target);
    assert_eq!(
        engine.controller(target),
        Some(B),
        "the borrowed artifact returns at end of turn"
    );
    assert!(
        tapped_by_the_trigger,
        "the expiring control effect still taps the artifact"
    );
}

/// The control effect fires a previous observer before the new observer
/// registers. Both creations already have their own reserved effect IDs.
#[test]
fn overlapping_controller_change_watchers_fire_once_and_preserve_the_next_registration() {
    for mode in [
        super::ExecutionMode::Checked,
        super::ExecutionMode::Production,
    ] {
        let Fixture {
            mut engine,
            borrower,
            borrower_two,
            target,
            control_device,
            ..
        } = fixture_with_device(BORROWER);
        engine.set_execution_mode(mode);
        activate_targeted_ability(&mut engine, A, borrower, target);
        pass(&mut engine, "first loan 1");
        pass(&mut engine, "first loan 2");
        assert_eq!(delayed_trigger_count(&engine), 1);
        assert_eq!(engine.controller(target), Some(A));
        pass(&mut engine, "give B priority");
        for (player, source) in [(B, control_device), (A, borrower_two)] {
            activate_targeted_ability(&mut engine, player, source, target);
            pass(&mut engine, "transfer 1");
            pass(&mut engine, "transfer 2");
            assert_eq!(engine.controller(target), Some(player));
            assert!(!tapped(&engine, target));
            assert_eq!(engine.stack_objects().len(), 1);
            assert_eq!(delayed_trigger_count(&engine), 1);
            pass(&mut engine, "tap 1");
            pass(&mut engine, "tap 2");
            assert!(tapped(&engine, target));
            assert!(engine.stack_objects().is_empty());
        }
        exile(&mut engine, target);
        assert_eq!(delayed_trigger_count(&engine), 0);
        assert_eq!(engine.stack_objects().len(), 1);
    }
}

fn fixture() -> Fixture {
    fixture_with_device(CONTROL_DEVICE)
}

fn fixture_with_device(device: &str) -> Fixture {
    let mut borrower = source(
        BORROWER,
        "Generic Unseen Borrower",
        // B has not started a turn yet in the overlapping loan fixture.
        // Both players need to be able to pay a tap cost immediately.
        if device == BORROWER {
            "Artifact"
        } else {
            "Creature — Human Wizard"
        },
        "{1}{U}, {T}: Untap target artifact an opponent controls and gain control of it until end of turn. It gains haste until end of turn. When you lose control of the artifact, tap it.",
    );
    borrower.mana_cost = Some("{1}{U}".into());
    let target = source(
        TARGET,
        "Generic Borrowed Artifact",
        "Artifact Creature — Construct",
        "",
    );
    let target_two = source(
        TARGET_TWO,
        "Generic Second Borrowed Artifact",
        "Artifact Creature — Construct",
        "",
    );
    let control_device = source(
        CONTROL_DEVICE,
        "Generic Control Device",
        "Artifact",
        "{0}: Gain control of target artifact for as long as you control this artifact.",
    );
    let pack = CardPack::from_sources(vec![borrower, target, target_two, control_device])
        .expect("controller-change Oracle compilation");
    let [borrower, target, target_two, control_device] = [BORROWER, TARGET, TARGET_TWO, device]
        .map(|oracle| pack.id_for_oracle(oracle).expect("definition"));
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"control-loss-tap"),
        [67; 32],
        pack,
        [
            (A, vec![borrower, borrower, borrower]),
            (B, vec![target, target_two, control_device]),
        ],
        3,
    )
    .expect("engine");
    engine.set_execution_mode(super::ExecutionMode::Production);
    for player in engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("root game")
        .players
        .values_mut()
    {
        player.unlimited_mana = true;
    }
    let [borrower, borrower_two, target, target_two, control_device] =
        install_on_battlefield(&mut engine, device);
    Fixture {
        engine,
        borrower,
        borrower_two,
        target,
        target_two,
        control_device,
    }
}

fn install_on_battlefield(engine: &mut MagicEngine, device: &str) -> [ObjectId; 5] {
    let borrower_definition = engine.pack.id_for_oracle(BORROWER).expect("definition");
    let borrowers = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(A)))
        .iter()
        .copied()
        .filter(|object| engine.card_definition(*object) == Some(borrower_definition))
        .collect::<Vec<_>>();
    let setup = [
        (borrowers[0], A),
        (borrowers[1], A),
        (object_in(engine, Some(B), ZoneKind::Hand, TARGET), B),
        (object_in(engine, Some(B), ZoneKind::Hand, TARGET_TWO), B),
        (object_in(engine, Some(B), ZoneKind::Hand, device), B),
    ];
    let requests = setup
        .into_iter()
        .map(|(object, controller)| {
            super::super::zone_move::plan(
                &*engine,
                &crate::state::TargetRef::Object(object),
                engine.location(ZoneKind::Battlefield, None),
                controller,
            )
            .unwrap()
            .unwrap()
        })
        .collect::<Vec<_>>();
    let zone_batch = engine.zone_batch(&requests).unwrap();
    let objects = zone_batch
        .transitions
        .iter()
        .map(|transition| transition.successors[0].object.id)
        .collect::<Vec<_>>()
        .try_into()
        .expect("five battlefield objects");
    let mut setup_meta = meta(engine, A, engine.state.revision.0 + 1);
    setup_meta.origin = crate::CommandOrigin::System;
    committed(&engine.commit(
        setup_meta,
        RulesSource::Rule(RuleTag(998)),
        vec![MagicEventKind::ZoneChanged(zone_batch)],
    ));
    objects
}

fn tapped(engine: &MagicEngine, object: ObjectId) -> bool {
    matches!(
        engine.rules_query().object(object).expect("object").role,
        crate::state::ObjectRole::Permanent(crate::state::PermanentState { tapped: true, .. })
    )
}

fn source(
    oracle: &str,
    name: &str,
    types: &str,
    oracle_text: &str,
) -> vizier_content_magic_compiler::CardSource {
    vizier_content_magic_compiler::CardSource {
        id: None,
        local_id: None,
        oracle_id: oracle.into(),
        name: name.into(),
        original_set_codes: Vec::new(),
        layout: "normal".into(),
        mana_cost: Some("{0}".into()),
        type_line: Some(types.into()),
        oracle_text: Some(oracle_text.into()),
        power: types.contains("Creature").then(|| "2".into()),
        toughness: types.contains("Creature").then(|| "2".into()),
        loyalty: None,
        defense: None,
        keywords: Vec::new(),
        produced_mana: None,
        colors: None,
        color_identity: None,
        color_indicator: None,
        games: Vec::new(),
        set: None,
        collector_number: None,
        scryfall_uri: None,
        all_parts: Vec::new(),
        card_faces: Vec::new(),
        attraction_light_sets: Vec::new(),
        audit_sidecar: std::collections::BTreeMap::new(),
    }
}

fn activate_targeted_ability(
    engine: &mut MagicEngine,
    player: PlayerId,
    source: ObjectId,
    target: ObjectId,
) {
    let id = engine.state.revision.0 + 1;
    let outcome = engine.submit(
        meta(engine, player, id),
        crate::MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
    let crate::MagicOutcome::Suspended(decision) = outcome else {
        panic!("target choice: {outcome:?}")
    };
    committed(
        &engine.submit(
            meta(engine, player, id),
            decision
                .choose_single(crate::Target::Object(target))
                .unwrap(),
        ),
    );
}

fn pass(engine: &mut MagicEngine, label: &str) {
    let player = engine.priority_holder().unwrap_or(A);
    let id = engine.state.revision.0 + 1;
    let outcome = engine.submit(meta(engine, player, id), crate::MagicCommand::PassPriority);
    assert!(
        matches!(outcome, crate::MagicOutcome::Committed(_)),
        "{label}: {outcome:?}"
    );
}

/// Runs the rest of this turn, its cleanup step, and the next turn's first
/// priority round, then reports whether anything tapped the object. The
/// engine puts a cleanup-step trigger on the stack at that first window.
fn end_turn_and_resolve_triggers(engine: &mut MagicEngine, object: ObjectId) -> bool {
    let turn = engine.active_flow().turn.ordinal;
    let mut observed = false;
    let mut guard = 0;
    while engine.active_flow().turn.ordinal <= turn + 1 {
        guard += 1;
        assert!(guard < 128, "the turn did not advance");
        if engine.active_flow().turn.ordinal > turn && observed {
            break;
        }
        let active = engine.active_player().expect("active player");
        let command = match engine.active_flow().priority {
            PriorityState::Window { holder, .. } | PriorityState::TriggerPlacement { holder } => {
                (holder, crate::MagicCommand::PassPriority)
            }
            PriorityState::Unavailable => match engine.active_flow().turn.step {
                Some(StepKind::DeclareAttackers) => (
                    active,
                    crate::MagicCommand::DeclareAttackers {
                        attacker_defenders: Vec::new(),
                        attackers: Vec::new(),
                        defender: engine.next_player(active),
                        bands: Vec::new(),
                    },
                ),
                Some(StepKind::DeclareBlockers) => (
                    engine.next_player(active),
                    crate::MagicCommand::DeclareBlockers { blocks: Vec::new() },
                ),
                step => panic!("unexpected unavailable priority at {step:?}"),
            },
        };
        let id = engine.state.revision.0 + 1;
        let outcome = engine.submit(meta(engine, command.0, id), command.1);
        let crate::MagicOutcome::Committed(batch) = outcome else {
            panic!("turn advance: {outcome:?}")
        };
        let tapped_by_trigger = batch.events.iter().any(|event| {
            matches!(
                &event.kind,
                MagicEventKind::PermanentChanged {
                    object: changed,
                    after,
                    ..
                } if *changed == object && after.tapped
            )
        });
        if tapped_by_trigger {
            assert_eq!(engine.active_flow().turn.ordinal, turn);
            assert_eq!(engine.active_flow().turn.step, Some(StepKind::Cleanup));
            observed = true;
        }
    }
    observed
}
