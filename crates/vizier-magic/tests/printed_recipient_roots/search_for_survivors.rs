//! Public graveyard order and a later random card visit (404.1–2, 608.2c–d).
use crate::common::{issued, issued_payment, pass, region, wire_pack};
use crate::knight::{object_in, root, root_with_graph};
use vizier_core::{CardDefId, DeterministicRng, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{
    DecisionValue, EventApplyError, MagicEventKind, ObjectRole, PhaseKind, RegionShuffleEvent,
    VisibilityScope, ZoneKind, apply_committed_batch,
};
use vizier_magic_wire::{
    CardPack, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SPELL: &str = "02fd4da6-6c6e-4143-a915-495c668de148";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const SOURCE: &str = include_str!("search_for_survivors.jsonl");

fn setup(pack: &CardPack, pile: &[&str]) -> (MagicEngine, u64) {
    let mut rows = vec![(SPELL, A, ZoneKind::Hand), (CRAB, B, ZoneKind::Graveyard)];
    rows.extend(std::iter::repeat_n((MOUNTAIN, A, ZoneKind::Battlefield), 3));
    rows.extend(pile.iter().map(|name| (*name, A, ZoneKind::Graveyard)));
    for owner in [A, B] {
        rows.extend(std::iter::repeat_n((FOREST, owner, ZoneKind::Library), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([91; 16]),
        [91; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..16 {
        let flow = game.state().active_flow_context().unwrap();
        if flow.flow().turn.phase == PhaseKind::PrecombatMain && flow.flow().turn.step.is_none() {
            return (game, id);
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("no first main phase")
}

fn definition(game: &MagicEngine, object: ObjectId) -> CardDefId {
    game.state()
        .active_object(object)
        .unwrap()
        .representation
        .card_like()
        .unwrap()
        .card_definition()
        .unwrap()
}

fn graveyard(game: &MagicEngine, player: PlayerId) -> Vec<CardDefId> {
    region(game, player, ZoneKind::Graveyard)
        .into_iter()
        .map(|id| definition(game, id))
        .collect()
}

fn zone_definitions(game: &MagicEngine, zone: ZoneKind) -> Vec<CardDefId> {
    let location = game.state().active_location(zone, None).unwrap();
    let mut definitions: Vec<_> = game
        .state()
        .active_objects_in(location)
        .unwrap()
        .iter()
        .map(|object| definition(game, *object))
        .collect();
    definitions.sort_unstable();
    definitions
}

fn public_roots(game: &MagicEngine) -> [MagicEngine; 2] {
    [A, B].map(|viewer| {
        let copy = root(game, viewer).expect("recipient root at priority");
        for player in [A, B] {
            assert_eq!(graveyard(&copy, player), graveyard(game, player));
        }
        for zone in [ZoneKind::Battlefield, ZoneKind::Exile, ZoneKind::Stack] {
            assert_eq!(zone_definitions(&copy, zone), zone_definitions(game, zone));
        }
        copy
    })
}

fn pay(game: &mut MagicEngine) -> u64 {
    let payment = game.pending_payment().unwrap();
    let command = game.pending_command_id().unwrap();
    let result = issued_payment(game, &payment, command);
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    command.0 + 1
}

fn cast(game: &mut MagicEngine, id: &mut u64) {
    let object = object_in(game, Some(A), ZoneKind::Hand, SPELL);
    let outcome = issued(game, id, A, &MagicCommand::CastSpell { object });
    if matches!(outcome, MagicOutcome::SuspendedPayment(_)) {
        let mut payer = root(game, A).expect("payment root");
        assert!(matches!(
            root(game, B),
            Err(SimulationError::IncompleteKnowledge)
        ));
        pay(&mut payer);
        object_in(&payer, None, ZoneKind::Stack, SPELL);
        *id = pay(game);
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    object_in(game, None, ZoneKind::Stack, SPELL);
}

fn reorder(game: &mut MagicEngine, id: &mut u64) -> RegionShuffleEvent {
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    let before = game.state().clone();
    let old = region(game, A, ZoneKind::Graveyard);
    let other = region(game, B, ZoneKind::Graveyard);
    let outcome = pass(game, id);
    // The prefix is itself a committed transaction. The retained cursor
    // owns the decision even when the pass reports that transaction.
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
        ),
        "expected opponent choice, got {outcome:?}"
    );
    let decision = game.pending_value_decision().unwrap();
    assert_eq!((decision.player, decision.authority), (A, A));
    assert_eq!(decision.candidates, [DecisionValue::Player(B)]);
    let batch = game.batches().last().unwrap();
    let mut shuffles = batch.events.iter().filter_map(|event| {
        if let MagicEventKind::RegionShuffled(shuffle) = &event.kind {
            assert_eq!(event.visibility, VisibilityScope::Private);
            Some(shuffle.as_ref())
        } else {
            assert!(!matches!(event.kind, MagicEventKind::RandomOutcome(_)));
            None
        }
    });
    let shuffle = shuffles.next().unwrap();
    assert!(shuffles.next().is_none());
    assert_eq!(shuffle.before, old);
    assert_eq!(
        shuffle.region,
        before
            .active_location(ZoneKind::Graveyard, Some(A))
            .unwrap()
            .region
    );
    assert!(shuffle.excluded.is_empty());
    let mut expected = old;
    let mut stream = DeterministicRng::from_snapshot(before.rng);
    let mut draws = Vec::new();
    for upper in (2..=expected.len()).rev() {
        let draw = stream.uniform_index(u64::try_from(upper).unwrap()).unwrap();
        expected.swap(upper - 1, usize::try_from(draw.result).unwrap());
        draws.push(draw);
    }
    assert_eq!(shuffle.draws, draws);
    assert_eq!(shuffle.rng_before, before.rng);
    assert_eq!(shuffle.rng_after, stream.snapshot());
    assert_eq!(game.state().rng, stream.snapshot());
    assert_eq!(shuffle.after, expected);
    assert_eq!(region(game, A, ZoneKind::Graveyard), expected);
    assert_eq!(region(game, B, ZoneKind::Graveyard), other);
    assert_eq!(
        shuffle.after_identity_epoch,
        shuffle.before_identity_epoch + 1
    );
    assert_eq!(
        game.state()
            .active_instance()
            .regions
            .get(shuffle.region)
            .unwrap()
            .identity_epoch,
        shuffle.after_identity_epoch
    );
    for player in [A, B] {
        assert!(game.recipient_library_shuffle(player, shuffle).is_err());
        assert!(
            game.recipient_knowledge_batch(player, batch)
                .unwrap()
                .0
                .is_empty()
        );
    }
    let replay =
        MagicEngine::production_replay(before.clone(), std::slice::from_ref(batch)).unwrap();
    assert_eq!(&replay, game.state());
    if expected.len() >= 2 {
        let mut forged = batch.events.clone();
        for event in &mut forged {
            if let MagicEventKind::RegionShuffled(value) = &mut event.kind {
                value.after.swap(0, 1);
            }
        }
        let mut retry = before.clone();
        assert_eq!(
            apply_committed_batch(&mut retry, &forged),
            Err(EventApplyError::InvalidShuffle)
        );
        assert_eq!(retry, before);
    }
    // An ordered stack with the same number of cards does not authorize a shuffle.
    if expected.len() == 1 {
        let mut forged = batch.events.clone();
        let stack = before.active_location(ZoneKind::Stack, None).unwrap();
        for event in &mut forged {
            if let MagicEventKind::RegionShuffled(value) = &mut event.kind {
                value.region = stack.region;
                value.before = before.active_objects_in(stack).unwrap().to_vec();
                value.after.clone_from(&value.before);
                value.before_identity_epoch = before
                    .active_instance()
                    .regions
                    .get(stack.region)
                    .unwrap()
                    .identity_epoch;
                value.after_identity_epoch = value.before_identity_epoch + 1;
            }
        }
        assert_eq!(
            apply_committed_batch(&mut before.clone(), &forged),
            Err(EventApplyError::InvalidShuffle)
        );
    }
    shuffle.clone()
}

fn actor_root(game: &MagicEngine) -> MagicEngine {
    let order = graveyard(game, A);
    let observer = root_with_graph(game, B, |graph| {
        assert!(graph.pending);
        assert_eq!(graph.decision_control.unwrap().authority, A);
        assert!(graph.pending_value_choice.is_none());
        assert!(graph.visible_library.is_empty());
        let visible: Vec<_> = graph
            .zones
            .iter()
            .flat_map(|zone| &zone.cards)
            .filter(|row| row.owner == A)
            .map(|row| row.representation.card_definition().unwrap())
            .collect();
        assert_eq!(visible, order);
    });
    assert!(matches!(
        observer,
        Err(SimulationError::IncompleteKnowledge)
    ));
    let forged = root_with_graph(game, A, |graph| {
        let choice = graph.pending_value_choice.as_mut().unwrap();
        assert!(choice.committed_prefix);
        choice.candidates = vec![DecisionValue::Player(A)];
    });
    assert!(matches!(forged, Err(SimulationError::InvalidObservation)));
    let actor = root(game, A).expect("choice after the committed shuffle");
    assert_eq!(graveyard(&actor, A), order);
    actor
}

fn answer(game: &mut MagicEngine) -> Option<ZoneKind> {
    let before = game.state().clone();
    let mut remaining = region(game, A, ZoneKind::Graveyard);
    let other = region(game, B, ZoneKind::Graveyard);
    let mut rng = DeterministicRng::from_snapshot(before.rng);
    let draw = (!remaining.is_empty()).then(|| {
        rng.uniform_index(u64::try_from(remaining.len()).unwrap())
            .unwrap()
    });
    let selected = draw
        .as_ref()
        .map(|draw| remaining.remove(usize::try_from(draw.result).unwrap()));
    let selected_def = selected.map(|object| definition(game, object));
    let choice = game.pending_value_decision().unwrap();
    assert_eq!(choice.candidates, [DecisionValue::Player(B)]);
    let mut id = game.pending_command_id().unwrap().0;
    let outcome = issued(
        game,
        &mut id,
        A,
        &MagicCommand::ChooseValue {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            value: DecisionValue::Player(B),
        },
    );
    let MagicOutcome::Committed(batch) = outcome else {
        panic!("expected the random choice and the move, got {outcome:?}")
    };
    let mut outcomes = Vec::new();
    let mut moved = Vec::new();
    let mut result = None;
    for event in &batch.events {
        assert!(!matches!(event.kind, MagicEventKind::RegionShuffled(_)));
        if let MagicEventKind::RandomOutcome(value) = &event.kind {
            assert_eq!(value.rng_before, before.rng);
            assert_eq!(value.rng_after, rng.snapshot());
            outcomes.push(value.draw);
        }
        if let MagicEventKind::ZoneChanged(changes) = &event.kind {
            for change in &changes.transitions {
                if Some(change.old_object) != selected {
                    continue;
                }
                assert_eq!(outcomes.len(), 1);
                moved.push(change.old_object);
                let [successor] = change.successors.as_slice() else {
                    panic!("one successor")
                };
                let old = before.active_object(change.old_object).unwrap();
                assert_eq!(
                    old.representation.card_like().unwrap().components(),
                    successor.component_lineage.as_slice()
                );
                assert_ne!(successor.object.id, change.old_object);
                assert_eq!(definition(game, successor.object.id), selected_def.unwrap());
                let creature = [BEAR, CRAB]
                    .iter()
                    .any(|name| game.card_pack().id_for_oracle(name) == selected_def);
                let destination = if creature {
                    ZoneKind::Battlefield
                } else {
                    ZoneKind::Exile
                };
                assert_eq!(
                    successor.object.location,
                    game.state().active_location(destination, None).unwrap()
                );
                if creature {
                    assert!(matches!(&successor.object.role, ObjectRole::Permanent(p)
                        if p.base_controller == A && !p.tapped));
                } else {
                    assert!(matches!(successor.object.role, ObjectRole::ZoneCard));
                    assert!(
                        successor
                            .object
                            .representation
                            .card_like()
                            .unwrap()
                            .face
                            .face_down
                            .is_none()
                    );
                }
                result = Some(destination);
            }
        }
    }
    assert_eq!(outcomes, draw.into_iter().collect::<Vec<_>>());
    assert_eq!(moved, selected.into_iter().collect::<Vec<_>>());
    assert_eq!(game.state().rng, rng.snapshot());
    remaining.push(object_in(game, Some(A), ZoneKind::Graveyard, SPELL));
    assert_eq!(region(game, A, ZoneKind::Graveyard), remaining);
    assert_eq!(region(game, B, ZoneKind::Graveyard), other);
    assert!(zone_definitions(game, ZoneKind::Stack).is_empty());
    assert_eq!(
        &MagicEngine::production_replay(before, std::slice::from_ref(&batch)).unwrap(),
        game.state()
    );
    result
}

#[test]
fn mixed_graveyards_preserve_order_through_both_random_visits() {
    let pack = wire_pack(SOURCE);
    // Complement the card types at all slots. The same draw must take the
    // other branch, even when the chosen card is one of two identical copies.
    let mut destinations = Vec::new();
    let mut actor_destinations = Vec::new();
    for pile in [[BEAR, BEAR, ISLAND, FOREST], [ISLAND, FOREST, BEAR, BEAR]] {
        let (mut game, mut id) = setup(&pack, &pile);
        let [mut first, mut second] = public_roots(&game);
        for copy in [&mut first, &mut second] {
            let mut next = 100;
            cast(copy, &mut next);
            reorder(copy, &mut next);
            assert!(answer(copy).is_some());
        }
        assert_eq!(graveyard(&first, A), graveyard(&second, A));
        cast(&mut game, &mut id);
        public_roots(&game);
        let mut retry = game.clone();
        let mut repeated_id = id;
        let shuffle = reorder(&mut game, &mut id);
        assert_eq!(reorder(&mut retry, &mut repeated_id), shuffle);
        let mut actor = actor_root(&game);
        actor_destinations.push(answer(&mut actor).unwrap());
        let destination = answer(&mut game).unwrap();
        assert_eq!(answer(&mut retry), Some(destination));
        assert_eq!(retry.state(), game.state());
        destinations.push(destination);
        public_roots(&game);
    }
    for outcomes in [destinations, actor_destinations] {
        assert!(outcomes.contains(&ZoneKind::Battlefield));
        assert!(outcomes.contains(&ZoneKind::Exile));
    }
}

#[test]
fn empty_and_singleton_graveyards_have_independent_draw_counts() {
    let pack = wire_pack(SOURCE);
    for (pile, destination) in [
        (&[][..], None),
        (&[CRAB][..], Some(ZoneKind::Battlefield)),
        (&[MOUNTAIN][..], Some(ZoneKind::Exile)),
    ] {
        let (mut game, mut id) = setup(&pack, pile);
        cast(&mut game, &mut id);
        let shuffle = reorder(&mut game, &mut id);
        assert!(shuffle.draws.is_empty());
        assert_eq!(shuffle.before, shuffle.after);
        let mut actor = actor_root(&game);
        assert_eq!(answer(&mut actor), destination);
        assert_eq!(answer(&mut game), destination);
        public_roots(&game);
    }
}
