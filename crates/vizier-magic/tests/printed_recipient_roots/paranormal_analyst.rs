//! Manifest dread carries one player's public graveyard arrivals through
//! ordering, resolution and the independent recipient's choice continuation.
use crate::common::{issued, issued_payment, pass, region, wire_pack};
use crate::knight::{object_in, root, root_with_graph};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SemanticObjectReference,
    SemanticTriggerCapture, SimulationError,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ANALYST: &str = "8cbe71d3-b77b-49a7-9c51-ed308011b8b0";
const DREAD: &str = "df5a66d1-61f6-44d9-b464-3ee739e78dce";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";

fn committed(outcome: &MagicOutcome) {
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn setup(observers: usize, library: &[&str]) -> (MagicEngine, u64) {
    use ZoneKind::{Battlefield, Graveyard, Hand, Library};
    let pack = wire_pack(include_str!("paranormal_analyst.jsonl"));
    let mut rows = vec![
        (DREAD, A, Hand),
        (FOREST, A, Battlefield),
        (FOREST, A, Battlefield),
        (ISLAND, A, Graveyard),
        (ANALYST, B, Battlefield),
        (ISLAND, B, Library),
    ];
    rows.extend(std::iter::repeat_n((ANALYST, A, Battlefield), observers));
    rows.extend(library.iter().map(|card| (*card, A, Library)));
    let cards = rows
        .into_iter()
        .map(|(card, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(card).unwrap(),
            zone,
            owner,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([144; 16]),
        [144; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while game
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
    {
        committed(&pass(&mut game, &mut id));
    }
    (game, id)
}

fn resolve(game: &mut MagicEngine, id: &mut u64) -> MagicOutcome {
    committed(&issued(game, id, A, &MagicCommand::PassPriority));
    issued(game, id, B, &MagicCommand::PassPriority)
}

fn cast(game: &mut MagicEngine, id: &mut u64) -> MagicOutcome {
    let object = object_in(game, Some(A), ZoneKind::Hand, DREAD);
    let outcome = issued(game, id, A, &MagicCommand::CastSpell { object });
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        let pending = game.pending_command_id().unwrap();
        committed(&issued_payment(game, &payment, pending));
        *id = pending.0 + 1;
    } else {
        committed(&outcome);
    }
    resolve(game, id)
}

fn manifest_bear(game: &mut MagicEngine, id: &mut u64) {
    let choice = game.pending_object_choice_decision().unwrap();
    assert_eq!(choice.authority, A);
    let bear = object_in(game, Some(A), ZoneKind::Library, BEAR);
    *id = game.pending_command_id().unwrap().0;
    committed(&issued(game, id, A, &choice.choose(bear).unwrap()));
}

fn take_arrival(game: &mut MagicEngine, id: &mut u64) {
    let choice = game.pending_object_group_decision().unwrap();
    assert_eq!(choice.authority, A);
    assert_eq!((choice.minimum, choice.maximum), (1, 1));
    let grave = |card| object_in(game, Some(A), ZoneKind::Graveyard, card);
    assert_eq!(choice.candidates, [grave(MEMNITE)]);
    assert!(choice.choose(Vec::new()).is_none());
    assert!(choice.choose(vec![grave(ISLAND)]).is_none());
    assert!(choice.choose(vec![grave(DREAD)]).is_none());
    let answer = choice.choose(vec![grave(MEMNITE)]).unwrap();
    *id = game.pending_command_id().unwrap().0;
    committed(&issued(game, id, A, &answer));
    assert_eq!(
        region(game, A, ZoneKind::Hand),
        [object_in(game, Some(A), ZoneKind::Hand, MEMNITE)]
    );
    assert_eq!(region(game, A, ZoneKind::Graveyard).len(), 2);
}

fn observed(game: &MagicEngine, viewer: PlayerId, count: usize) -> MagicEngine {
    root_with_graph(game, viewer, |graph| {
        let face_down = graph
            .battlefield
            .iter()
            .find(|row| row.representation.face_down_rule().is_some())
            .unwrap();
        assert_eq!(face_down.characteristics.power.unwrap().get(), 2);
        assert_eq!(
            face_down.representation.card_definition(),
            (viewer == A).then(|| game.card_pack().id_for_oracle(BEAR).unwrap())
        );
        assert_eq!(graph.stack.len(), count);
        for row in &graph.stack {
            let trigger = row.references.triggered.as_ref().unwrap();
            assert_eq!(trigger.controller, A);
            let [
                SemanticTriggerCapture::Player(A),
                SemanticTriggerCapture::Object(SemanticObjectReference::Present(handle)),
            ] = trigger.captures.as_slice()
            else {
                panic!("expected one graveyard arrival");
            };
            let card = graph
                .zones
                .iter()
                .flat_map(|zone| &zone.cards)
                .find(|card| card.handle == *handle)
                .unwrap();
            assert_eq!(
                card.representation.card_definition(),
                game.card_pack().id_for_oracle(MEMNITE)
            );
        }
    })
    .unwrap()
}

#[test]
fn private_manifest_and_public_arrival_resume_from_issued_views() {
    let (mut game, mut id) = setup(1, &[MEMNITE, BEAR]);
    for viewer in [A, B] {
        root(&game, viewer).unwrap();
    }
    assert!(matches!(
        cast(&mut game, &mut id),
        MagicOutcome::SuspendedObjectChoice(_)
    ));
    assert!(matches!(
        root_with_graph(&game, B, |graph| {
            assert!(graph.pending);
            assert!(graph.pending_object_choice.is_none());
        }),
        Err(SimulationError::IncompleteKnowledge)
    ));
    let mut private = root(&game, A).unwrap();
    let mut private_id = id;
    manifest_bear(&mut private, &mut private_id);
    observed(&private, B, 1);
    manifest_bear(&mut game, &mut id);
    for viewer in [A, B] {
        let mut copy = observed(&game, viewer, 1);
        let mut next = id;
        assert!(matches!(
            resolve(&mut copy, &mut next),
            MagicOutcome::SuspendedObjectGroup(_)
        ));
        take_arrival(&mut copy, &mut next);
    }
    // A visible object of the wrong zone is not a valid arrival.
    assert!(
        root_with_graph(&game, A, |graph| {
            let wrong = graph.battlefield[0].handle;
            graph.stack[0]
                .references
                .triggered
                .as_mut()
                .unwrap()
                .captures[1] =
                SemanticTriggerCapture::Object(SemanticObjectReference::Present(wrong));
        })
        .is_err()
    );
    assert!(
        root_with_graph(&game, A, |graph| {
            graph.stack[0]
                .references
                .triggered
                .as_mut()
                .unwrap()
                .captures[0] = SemanticTriggerCapture::Player(B);
        })
        .is_err()
    );
    assert!(matches!(
        resolve(&mut game, &mut id),
        MagicOutcome::SuspendedObjectGroup(_)
    ));
    let mut pending = root(&game, A).unwrap();
    let mut pending_id = id;
    take_arrival(&mut pending, &mut pending_id);
    assert!(matches!(
        root_with_graph(&game, B, |graph| assert!(
            graph.pending_object_group.is_none()
        )),
        Err(SimulationError::IncompleteKnowledge)
    ));
    take_arrival(&mut game, &mut id);
    for viewer in [A, B] {
        observed(&game, viewer, 0);
    }
}

#[test]
fn competing_observers_cannot_take_the_departed_member_twice() {
    let (mut game, mut id) = setup(2, &[MEMNITE, BEAR]);
    assert!(matches!(
        cast(&mut game, &mut id),
        MagicOutcome::SuspendedObjectChoice(_)
    ));
    manifest_bear(&mut game, &mut id);
    let mut ordered = root(&game, A).unwrap();
    let decision = ordered.pending_trigger_order_decision().unwrap();
    id = ordered.pending_command_id().unwrap().0;
    committed(&issued(
        &mut ordered,
        &mut id,
        A,
        &MagicCommand::ChooseTriggerOrder {
            decision_id: decision.id,
            decision_revision: decision.expected_revision,
            order: vec![2, 1],
        },
    ));
    for viewer in [A, B] {
        let mut copy = observed(&ordered, viewer, 2);
        let mut next = id;
        assert!(matches!(
            resolve(&mut copy, &mut next),
            MagicOutcome::SuspendedObjectGroup(_)
        ));
        take_arrival(&mut copy, &mut next);
        let mut last = root_with_graph(&copy, viewer, |graph| {
            let trigger = graph.stack[0].references.triggered.as_ref().unwrap();
            assert!(matches!(
                trigger.captures.as_slice(),
                [
                    SemanticTriggerCapture::Player(A),
                    SemanticTriggerCapture::Object(SemanticObjectReference::Snapshot(_))
                ]
            ));
        })
        .unwrap();
        committed(&resolve(&mut last, &mut next));
        assert_eq!(region(&last, A, ZoneKind::Hand).len(), 1);
        assert_eq!(region(&last, A, ZoneKind::Graveyard).len(), 2);
    }
}

#[test]
fn incomplete_library_still_observes_the_action_and_returns_nothing() {
    for library in [vec![], vec![BEAR]] {
        let (mut game, mut id) = setup(1, &library);
        let outcome = cast(&mut game, &mut id);
        if library.is_empty() {
            committed(&outcome);
        } else {
            assert!(matches!(outcome, MagicOutcome::SuspendedObjectChoice(_)));
            manifest_bear(&mut game, &mut id);
        }
        for viewer in [A, B] {
            let mut copy = root_with_graph(&game, viewer, |graph| {
                assert_eq!(graph.stack.len(), 1);
                assert_eq!(
                    graph.stack[0]
                        .references
                        .triggered
                        .as_ref()
                        .unwrap()
                        .captures,
                    [SemanticTriggerCapture::Player(A)]
                );
            })
            .unwrap();
            let mut next = id;
            committed(&resolve(&mut copy, &mut next));
            assert!(region(&copy, A, ZoneKind::Hand).is_empty());
            assert_eq!(region(&copy, A, ZoneKind::Graveyard).len(), 2);
        }
    }
}
