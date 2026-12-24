//! Hymn to Tourach: random discard bounds, replay witnesses and RNG consumption.

use super::test_support::Driver;
use crate::state::{
    CardSubstrate, CastMethod, DiscardCause, MagicEventKind, ManaKind, MatchStatus, ObjectRole,
    PhaseKind, PlayerTopology, RegionRandomSelectionEvent, SeatId, StepKind, TargetRef,
    TopologyDescriptor, VirtualObjectKind, ZoneKind, ZoneMoveReason,
};
use crate::{CardPack, MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, Target};
use vizier_core::{MatchId, ObjectId, PlayerId, RngAlgorithm};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const C: PlayerId = PlayerId(3);
const D: PlayerId = PlayerId(4);
const HYMN: &str = "992d9a72-d34d-47d7-96fb-37f0efb515ef";
const LOTUS: &str = "5089ec1a-f881-4d55-af14-5d996171203b";
const FORK: &str = "50c53ae0-51ba-4046-ac74-87c65e688032";

fn pack() -> CardPack {
    let supported = include_str!("../../../../fixtures/cards/supported-playtest.jsonl");
    let fem = include_str!("../../../../fixtures/cards/sets/FEM/candidates.jsonl");
    let source = [HYMN, LOTUS, FORK]
        .iter()
        .map(|id| {
            supported
                .lines()
                .chain(fem.lines())
                .find(|line| line.contains(*id))
                .unwrap()
        })
        .collect::<Vec<_>>()
        .join("\n");
    crate::game::test_support::oracle_fixture_pack(&source)
}

fn engine(first: PlayerId) -> MagicEngine {
    let pack = pack();
    let order = if first == B {
        [B, A, C, D]
    } else {
        [C, A, B, D]
    };
    let mut topology = TopologyDescriptor::standard_two_player([order[0], order[1]], 20_i64.into());
    topology.players = order
        .into_iter()
        .enumerate()
        .map(|(seat, player)| PlayerTopology {
            seat: SeatId(u32::try_from(seat).unwrap()),
            player,
            starting_life: 20_i64.into(),
        })
        .collect();
    let decks = order
        .into_iter()
        .map(|player| {
            let mut deck = vec![pack.id_for_oracle(LOTUS).unwrap(); 8];
            let hand = match player {
                A => [HYMN, LOTUS, LOTUS],
                C => [FORK, LOTUS, LOTUS],
                _ => [LOTUS; 3],
            };
            deck.extend(hand.map(|id| pack.id_for_oracle(id).unwrap()));
            (player, deck)
        })
        .collect();
    MagicEngine::new_with_topology(
        MatchId(*b"hymn-runtime-01!"),
        [23; 32],
        pack,
        &topology,
        decks,
        3,
    )
    .unwrap()
}

fn zone(engine: &MagicEngine, player: Option<PlayerId>, kind: ZoneKind) -> Vec<ObjectId> {
    let game = engine.state().root_instance();
    let region = match (kind, player) {
        (ZoneKind::Hand, Some(p)) => game.players[&p].regions.hand,
        (ZoneKind::Graveyard, Some(p)) => game.players[&p].regions.graveyard,
        (kind, None) => game.regions.iter().find(|(_, r)| r.kind == kind).unwrap().0,
        _ => panic!("unsupported test zone"),
    };
    game.regions.get(region).unwrap().loose_objects.clone()
}

fn named(engine: &MagicEngine, player: PlayerId, kind: ZoneKind, oracle: &str) -> ObjectId {
    let owner = (kind != ZoneKind::Battlefield).then_some(player);
    zone(engine, owner, kind)
        .into_iter()
        .find(|id| {
            let object = engine.state().objects().get(*id).unwrap();
            engine.object_owner(*id) == Some(player)
                && object
                    .representation
                    .card_like()
                    .and_then(crate::state::CardLikeRepresentation::card_definition)
                    == engine.card_pack().id_for_oracle(oracle)
        })
        .expect("named owned card")
}

fn advance_to_a(engine: &mut MagicEngine, driver: &mut Driver) {
    for _ in 0..100 {
        let view = engine.project(A);
        if view.turn.active_player == Some(A) && view.turn.phase == PhaseKind::PrecombatMain {
            return;
        }
        if let Some(holder) = view.priority.holder {
            driver.commit(engine, holder, MagicCommand::PassPriority);
        } else {
            let active = view.turn.active_player.unwrap();
            match view.turn.step {
                Some(StepKind::DeclareAttackers) => driver.commit(
                    engine,
                    active,
                    MagicCommand::DeclareAttackers {
                        attacker_defenders: Vec::new(),
                        attackers: vec![],
                        defender: A,
                        bands: vec![],
                    },
                ),
                Some(StepKind::DeclareBlockers) => {
                    driver.commit(engine, A, MagicCommand::DeclareBlockers { blocks: vec![] });
                }
                step => panic!("unexpected setup boundary: {step:?}"),
            }
        }
    }
    panic!("bounded setup turn");
}

fn play_lotus(engine: &mut MagicEngine, driver: &mut Driver, player: PlayerId) {
    let object = named(engine, player, ZoneKind::Hand, LOTUS);
    driver.commit(engine, player, MagicCommand::CastSpell { object });
    driver.resolve(engine);
}

fn mana(engine: &mut MagicEngine, driver: &mut Driver, player: PlayerId, kind: ManaKind) {
    let source = named(engine, player, ZoneKind::Battlefield, LOTUS);
    driver.commit(
        engine,
        player,
        MagicCommand::ActivateManaAbility {
            activation: ManaAbilityActivation {
                source,
                ability_ordinal: 0,
                mana_kind: Some(kind.into()),
                sacrifice: None,
                counters_removed: None,
            },
        },
    );
}

fn cast_target(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    player: PlayerId,
    oracle: &str,
    target: Target,
) {
    let object = named(engine, player, ZoneKind::Hand, oracle);
    let MagicOutcome::Suspended(decision) = driver.submit(
        engine,
        player,
        MagicCommand::CastSpell { object },
        String::new(),
    ) else {
        panic!("canonical spell goes directly to player/stack target selection, with no X");
    };
    assert_eq!(decision.groups.len(), 1);
    assert_eq!(
        (decision.groups[0].minimum, decision.groups[0].maximum),
        (1, 1)
    );
    driver.commit(engine, player, decision.choose_single(target).unwrap());
}

fn prepare_hymn(engine: &mut MagicEngine, driver: &mut Driver) -> ObjectId {
    play_lotus(engine, driver, A);
    mana(engine, driver, A, ManaKind::Black);
    cast_target(engine, driver, A, HYMN, Target::Player(B));
    let original = zone(engine, None, ZoneKind::Stack)[0];
    assert_spell(engine, original, A, B, CastMethod::Normal);
    driver.checkpoint(engine);
    original
}

fn assert_spell(
    engine: &MagicEngine,
    object: ObjectId,
    controller: PlayerId,
    target: PlayerId,
    via: CastMethod,
) {
    let ObjectRole::Spell(spell) = &engine.state().objects().get(object).unwrap().role else {
        panic!("spell");
    };
    assert_eq!(spell.controller, controller);
    assert_eq!(spell.cast_via, via);
    assert!(spell.choices.variables.is_empty());
    assert!(spell.choices.ordered_objects.is_empty());
    assert_eq!(
        spell.choices.targets().collect::<Vec<_>>(),
        [&TargetRef::Player(target)]
    );
}

fn selections(engine: &MagicEngine) -> Vec<&RegionRandomSelectionEvent> {
    engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| {
            if let MagicEventKind::RegionRandomSelection(selection) = &event.kind {
                Some(selection.as_ref())
            } else {
                None
            }
        })
        .collect()
}

fn assert_replay(engine: &MagicEngine, driver: &Driver) {
    assert!(!driver.restored.is_empty());
    let record = engine.serialization_record();
    let replayed = MagicEngine::production_replay(record.initial_state, engine.batches())
        .expect("production event replay");
    assert_eq!(&replayed, engine.state());
    assert_eq!(replayed.canonical_hash(), engine.state().canonical_hash());
    assert_eq!(
        replayed.event_chain_hash(),
        engine.state().event_chain_hash()
    );
    assert!(matches!(engine.state().status(), MatchStatus::InProgress));
    for restored in &driver.restored {
        assert_eq!(
            restored.serialization_record(),
            engine.serialization_record()
        );
    }
}

fn discard_transitions(engine: &MagicEngine) -> Vec<&crate::state::ZoneTransition> {
    engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .flat_map(|event| match &event.kind {
            MagicEventKind::ZoneChanged(batch) => batch.transitions.as_slice(),
            _ => &[],
        })
        .filter(|transition| matches!(transition.reason, ZoneMoveReason::Discard(_)))
        .collect()
}

// Fixed seed and match ID above define replay witnesses, never player choices.
fn assert_pinned_draws(event: &RegionRandomSelectionEvent, before: &[ObjectId]) {
    let expected: &[(u64, u64, u128, u128)] = match before.len() {
        1 => &[(1, 0, 0, 2)],
        2 => &[(2, 1, 0, 2), (1, 0, 2, 4)],
        3 => &[(3, 1, 0, 2), (2, 0, 2, 4)],
        _ => panic!("bounded hand witness"),
    };
    assert_eq!(
        event
            .draws
            .iter()
            .map(|draw| {
                assert_eq!(draw.algorithm, RngAlgorithm::VizierChaCha20V1);
                (draw.domain, draw.result, draw.before_word, draw.after_word)
            })
            .collect::<Vec<_>>(),
        expected
    );
    let selected = if before.len() == 1 {
        vec![before[0]]
    } else {
        vec![before[1], before[0]]
    };
    assert_eq!(event.selected, selected);
}

fn assert_discard(engine: &MagicEngine, target: PlayerId, before: &[ObjectId]) {
    let count = before.len().min(2);
    assert_eq!(
        zone(engine, Some(target), ZoneKind::Hand).len(),
        before.len() - count
    );
    assert_eq!(zone(engine, Some(target), ZoneKind::Graveyard).len(), count);
    let transitions = discard_transitions(engine);
    assert_eq!(transitions.len(), count);
    assert!(
        transitions
            .iter()
            .all(|t| t.reason == ZoneMoveReason::Discard(DiscardCause::Effect))
    );
    let events = selections(engine);
    if count == 0 {
        assert!(events.is_empty());
        return;
    }
    assert_eq!(events.len(), 1);
    let event = events[0];
    assert_eq!(event.candidates, before);
    assert_eq!(event.selected.len(), count);
    assert_eq!(
        transitions.iter().map(|t| t.old_object).collect::<Vec<_>>(),
        event.selected
    );
    for transition in transitions {
        assert_eq!(transition.successors.len(), 1);
        let successor = &transition.successors[0];
        assert_eq!(
            successor.component_lineage,
            transition
                .last_known
                .object
                .representation
                .card_like()
                .unwrap()
                .components()
        );
        assert!(zone(engine, Some(target), ZoneKind::Graveyard).contains(&successor.object.id));
    }
    assert_eq!(event.draws.len(), count);
    assert_pinned_draws(event, before);
    for old in &event.selected {
        assert!(
            engine.state().objects().get(*old).is_none(),
            "discard retires the old incarnation"
        );
    }
    assert_eq!(event.rng_after, engine.state().serialization_record().rng);
    assert_eq!(
        event.rng_before,
        engine
            .serialization_record()
            .initial_state
            .serialization_record()
            .rng
    );
}

#[test]
fn fixed_random_discard_is_hand_bounded_and_replays() {
    for size in 0..=3 {
        let mut engine = engine(B);
        let mut driver = Driver::new();
        for _ in size..3 {
            play_lotus(&mut engine, &mut driver, B);
        }
        advance_to_a(&mut engine, &mut driver);
        let before = zone(&engine, Some(B), ZoneKind::Hand);
        assert_eq!(before.len(), size);
        let rng_before = engine.state().serialization_record().rng;
        prepare_hymn(&mut engine, &mut driver);
        let others = [A, C, D].map(|p| zone(&engine, Some(p), ZoneKind::Hand));
        driver.resolve(&mut engine);
        assert_discard(&engine, B, &before);
        assert_eq!(
            [A, C, D].map(|p| zone(&engine, Some(p), ZoneKind::Hand)),
            others
        );
        if size == 0 {
            assert_eq!(engine.state().serialization_record().rng, rng_before);
        }
        named(&engine, A, ZoneKind::Graveyard, HYMN);
        assert!(zone(&engine, None, ZoneKind::Stack).is_empty());
        assert_replay(&engine, &driver);
    }
}

#[test]
fn fixed_random_discard_copy_survives_original_caster_departure() {
    for replaced in [false, true] {
        let mut engine = engine(C);
        let mut driver = Driver::new();
        play_lotus(&mut engine, &mut driver, C);
        advance_to_a(&mut engine, &mut driver);
        let original = prepare_hymn(&mut engine, &mut driver);
        while engine.project(B).priority.holder != Some(C) {
            assert!(matches!(
                driver.pass_holder(&mut engine),
                MagicOutcome::Committed(_)
            ));
        }
        mana(&mut engine, &mut driver, C, ManaKind::Red);
        cast_target(&mut engine, &mut driver, C, FORK, Target::Object(original));
        let decision = (0..4)
            .find_map(|_| match driver.pass_holder(&mut engine) {
                MagicOutcome::Suspended(d) => Some(d),
                MagicOutcome::Committed(_) => None,
                outcome => panic!("unexpected copy outcome: {outcome:?}"),
            })
            .expect("copy target decision");
        assert_eq!(decision.player, C);
        driver.checkpoint(&engine);
        let target = if replaced { D } else { B };
        let answer = if replaced {
            decision.choose_single(Target::Player(target)).unwrap()
        } else {
            decision.cancel()
        };
        driver.commit(&mut engine, C, answer);
        let stack = zone(&engine, None, ZoneKind::Stack);
        assert_eq!(stack.len(), 2);
        assert_eq!(stack[0], original);
        let copy = stack[1];
        assert_spell(&engine, copy, C, target, CastMethod::Copy);
        let object = engine.state().objects().get(copy).unwrap();
        assert!(matches!(
            &object.representation.card_like().unwrap().substrate,
            CardSubstrate::Virtual {
                owner: C,
                kind: VirtualObjectKind::SpellCopy,
                ..
            }
        ));
        driver.checkpoint(&engine);
        let before = zone(&engine, Some(target), ZoneKind::Hand);
        let other = if replaced { B } else { D };
        let other_hand = zone(&engine, Some(other), ZoneKind::Hand);
        let c_hand = zone(&engine, Some(C), ZoneKind::Hand);
        driver.commit(&mut engine, A, MagicCommand::Concede);
        assert!(engine.state().objects().get(original).is_none());
        assert_eq!(zone(&engine, None, ZoneKind::Stack), [copy]);
        assert_spell(&engine, copy, C, target, CastMethod::Copy);
        driver.checkpoint(&engine);
        driver.resolve(&mut engine);
        assert_discard(&engine, target, &before);
        assert_eq!(zone(&engine, Some(other), ZoneKind::Hand), other_hand);
        assert_eq!(zone(&engine, Some(C), ZoneKind::Hand), c_hand);
        assert!(engine.state().objects().get(copy).is_none());
        assert!(zone(&engine, None, ZoneKind::Stack).is_empty());
        assert_replay(&engine, &driver);
    }
}

#[test]
fn departed_random_discard_target_consumes_no_rng() {
    let mut engine = engine(B);
    let mut driver = Driver::new();
    advance_to_a(&mut engine, &mut driver);
    prepare_hymn(&mut engine, &mut driver);
    let rng = engine.state().serialization_record().rng;
    let others = [A, C, D].map(|p| zone(&engine, Some(p), ZoneKind::Hand));
    driver.commit(&mut engine, B, MagicCommand::Concede);
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    assert!(selections(&engine).is_empty());
    assert!(discard_transitions(&engine).is_empty());
    assert_eq!(engine.state().serialization_record().rng, rng);
    assert_eq!(
        [A, C, D].map(|p| zone(&engine, Some(p), ZoneKind::Hand)),
        others
    );
    named(&engine, A, ZoneKind::Graveyard, HYMN);
    assert!(zone(&engine, None, ZoneKind::Stack).is_empty());
    assert_replay(&engine, &driver);
}
