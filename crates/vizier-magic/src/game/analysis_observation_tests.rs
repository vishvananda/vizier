use super::*;
use crate::game::tests::instance_isolation::move_card;
use crate::state::{
    CardSubstrate, CounterKindId, GameInt, KnowledgeMask, Representation, RuleTag, RulesSource,
    VirtualObjectKind,
};
use crate::{CardPack, MagicCommandMeta, MagicOutcome};
use vizier_core::{ActorId, ClientCommandId, EventSeq, MatchId, ObjectId, StateRevision};

const CARDS: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/vertical-slice.jsonl"
));
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";

fn engine(twin: bool) -> MagicEngine {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let forest = pack.id_for_oracle(FOREST).unwrap();
    let bears = pack.id_for_oracle(BEARS).unwrap();
    let bolt = pack.id_for_oracle(BOLT).unwrap();
    let ours = if twin {
        vec![bolt, bears, forest, bolt]
    } else {
        vec![forest, forest, bears, bolt]
    };
    MagicEngine::new_with_opening_hands(
        MatchId([if twin { 42 } else { 7 }; 16]),
        [if twin { 91 } else { 3 }; 32],
        pack,
        [
            (PlayerId(1), ours),
            (PlayerId(2), vec![if twin { bolt } else { bears }; 4]),
        ],
        3,
    )
    .unwrap()
}

fn card(engine: &MagicEngine, player: PlayerId, kind: ZoneKind, oracle: &str) -> ObjectId {
    let definition = engine.pack.id_for_oracle(oracle).unwrap();
    *engine
        .objects_in(engine.location(kind, Some(player)))
        .iter()
        .find(|object| engine.card_definition(**object) == Some(definition))
        .unwrap()
}

fn grant(engine: &mut MagicEngine, viewer: PlayerId, objects: &[ObjectId]) {
    let source = RulesSource::Rule(RuleTag(998));
    let events = crate::game::knowledge::objects_mutations(
        engine.rules_query(),
        &source,
        &[viewer],
        objects,
    )
    .unwrap();
    commit_events(engine, events);
}

fn commit_events(engine: &mut MagicEngine, events: Vec<crate::state::MagicEventKind>) {
    let source = RulesSource::Rule(RuleTag(998));
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(1),
        actor: ActorId(101),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::System,
    };
    assert!(matches!(
        engine.commit(meta, source, events),
        MagicOutcome::Committed(_)
    ));
}

fn known(zone: &AnalysisZone) -> usize {
    zone.cards
        .iter()
        .filter(|card| matches!(card, AnalysisCardSlot::Known(_)))
        .count()
}

#[test]
fn battlefield_facts_and_handles_ignore_allocation_and_private_history() {
    let mut first = engine(false);
    let mut second = engine(true);
    let mut moved = Vec::new();
    for engine in [&mut first, &mut second] {
        let forest = card(engine, PlayerId(1), ZoneKind::Hand, FOREST);
        let bears = card(engine, PlayerId(1), ZoneKind::Hand, BEARS);
        moved.push(move_card(engine, forest, ZoneKind::Battlefield));
        let bear = move_card(engine, bears, ZoneKind::Battlefield);
        engine
            .state
            .objects_mut()
            .get_mut(bear)
            .unwrap()
            .counters
            .insert(CounterKindId(1), GameInt::new(2));
    }
    assert_ne!(moved[0], moved[1]);
    second.state.revision = StateRevision(54321);
    second.state.next_event = EventSeq(98765);
    let before = first.state.canonical_hash();
    let a = first.observe_for_analysis(PlayerId(1)).unwrap();
    let b = second.observe_for_analysis(PlayerId(1)).unwrap();
    assert_eq!(a, b);
    assert_eq!(
        a.battlefield
            .iter()
            .map(|card| card.handle.0)
            .collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert_eq!(first.state.canonical_hash(), before);
    assert!(
        a.battlefield
            .iter()
            .any(|card| card.facts.counters == vec![(CounterKindId(1), 2)])
    );
}

#[test]
fn revealed_hand_is_viewer_scoped_and_lost_knowledge_returns_to_unknown() {
    let mut engine = engine(false);
    let before = engine.observe_for_analysis(PlayerId(1)).unwrap();
    let object = card(&engine, PlayerId(2), ZoneKind::Hand, BEARS);
    grant(&mut engine, PlayerId(1), &[object]);
    let after = engine.observe_for_analysis(PlayerId(1)).unwrap();
    let hand = after
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(PlayerId(2)))
        .unwrap();
    assert_eq!(hand.cards.len(), 3);
    assert_eq!(known(hand), 1);
    assert_ne!(after, before);
    let game = engine.state.active_game_id();
    engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .knowledge
        .viewers
        .get_mut(&PlayerId(1))
        .unwrap()
        .object_grants
        .clear();
    assert_eq!(engine.observe_for_analysis(PlayerId(1)).unwrap(), before);
    assert!(
        !engine
            .rules_query()
            .object_knowledge(PlayerId(1), object)
            .contains(KnowledgeMask::DEFINITION)
    );
}

#[test]
fn unknown_library_slots_do_not_infer_card_ownership_from_zone() {
    let mut engine = engine(false);
    let library = engine.location(ZoneKind::Library, Some(PlayerId(2)));
    let object = engine.objects_in(library)[0];
    let before = engine.observe_for_analysis(PlayerId(1)).unwrap();
    let events = crate::game::object_owner::mutations(&engine.state, object, PlayerId(1)).unwrap();
    commit_events(&mut engine, events);
    assert_eq!(engine.owner(object), Some(PlayerId(1)));
    assert_eq!(engine.observe_for_analysis(PlayerId(1)).unwrap(), before);
    grant(&mut engine, PlayerId(1), &[object]);
    let revealed = engine.observe_for_analysis(PlayerId(1)).unwrap();
    let zone = revealed
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(PlayerId(2)))
        .unwrap();
    assert_eq!(known(zone), 1);
    assert_ne!(revealed, before);
}

#[test]
fn partially_known_library_does_not_reveal_positions_or_order() {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let forest = pack.id_for_oracle(FOREST).unwrap();
    let bears = pack.id_for_oracle(BEARS).unwrap();
    let bolt = pack.id_for_oracle(BOLT).unwrap();
    let mut engine = MagicEngine::new(
        MatchId([17; 16]),
        [19; 32],
        pack,
        [
            (PlayerId(1), vec![forest; 5]),
            (PlayerId(2), vec![forest, bears, bolt, forest, bolt]),
        ],
    )
    .unwrap();
    let library = engine.location(ZoneKind::Library, Some(PlayerId(2)));
    let cards = engine.objects_in(library).to_vec();
    grant(&mut engine, PlayerId(1), &[cards[1], cards[2]]);
    let before = engine.observe_for_analysis(PlayerId(1)).unwrap();
    let zone = before
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(PlayerId(2)))
        .unwrap();
    assert_eq!(zone.cards.len(), 5);
    assert_eq!(known(zone), 2);
    let game = engine.state.active_game_id();
    // Permute order without changing allowed identity knowledge. This models
    // different private positions consistent with the same revealed multiset.
    engine
        .state
        .instances
        .get_mut(game)
        .unwrap()
        .regions
        .get_mut(library.region)
        .unwrap()
        .loose_objects = vec![cards[4], cards[2], cards[3], cards[0], cards[1]].into();
    assert_ne!(engine.objects_in(library), cards);
    assert_eq!(engine.observe_for_analysis(PlayerId(1)).unwrap(), before);
}

#[test]
fn face_down_zone_cards_are_uniformly_unknown_even_with_owner_knowledge() {
    let mut engine = engine(false);
    let object = card(&engine, PlayerId(1), ZoneKind::Hand, BEARS);
    let Representation::CardLike(card) = &mut engine
        .state
        .objects_mut()
        .get_mut(object)
        .unwrap()
        .representation
    else {
        panic!("card");
    };
    card.face.face_down = Some(RuleTag(1));
    let before = engine.observe_for_analysis(PlayerId(1)).unwrap();
    let definition = engine.pack.id_for_oracle(BOLT).unwrap();
    let Representation::CardLike(card) = &mut engine
        .state
        .objects_mut()
        .get_mut(object)
        .unwrap()
        .representation
    else {
        panic!("card");
    };
    card.substrate = CardSubstrate::Virtual {
        definition,
        owner: PlayerId(1),
        kind: VirtualObjectKind::RulesCreated,
        created_by: EventSeq(999),
    };
    assert_eq!(engine.observe_for_analysis(PlayerId(1)).unwrap(), before);
    let hand = before
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(PlayerId(1)))
        .unwrap();
    assert_eq!(known(hand), 2);
    assert_eq!(hand.cards.len(), 3);
}

#[test]
fn simulation_is_unavailable_even_for_simple_boards_and_when_semantics_change() {
    let mut engine = engine(false);
    let initial = engine.observe_for_analysis(PlayerId(1)).unwrap();
    assert_eq!(
        initial.simulation_admission(),
        crate::AnalysisUnavailable::PublicSemanticsIncomplete
    );
    let object = card(&engine, PlayerId(1), ZoneKind::Hand, BEARS);
    let object = move_card(&mut engine, object, ZoneKind::Battlefield);
    let ObjectRole::Permanent(permanent) =
        &mut engine.state.objects_mut().get_mut(object).unwrap().role
    else {
        panic!("permanent");
    };
    permanent.phased_out = true;
    let complex = engine.observe_for_analysis(PlayerId(1)).unwrap();
    assert_eq!(
        complex.simulation_admission(),
        initial.simulation_admission()
    );
    assert_ne!(complex, initial);
    for viewer in [PlayerId(0), PlayerId(3), PlayerId(u32::MAX)] {
        assert_eq!(
            engine.observe_for_analysis(viewer),
            Err(InvalidAnalysisViewer)
        );
    }
}
