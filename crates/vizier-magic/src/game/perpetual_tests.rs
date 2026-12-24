//! Perpetual records follow a card and stay private in a hidden zone. No rule
//! of the Comprehensive Rules covers them. A state of a thousand cards is too
//! large for a `PlayerView` export, so no compliance case can hold it.
use super::perpetual::{PerpetualRequest, plan};
use super::test_support::{engine_with_card_source_and_opening, move_batch_to_zone};
use super::{MagicCommandMeta, MagicOutcome};
use crate::state::{
    GameInt, ObjectReference, ObjectRole, RuleTag, RulesSource, ZoneKind, perpetual,
};
use crate::{CommandOrigin, MagicEngine};
use vizier_core::{ActorId, ClientCommandId, MatchId, ObjectId, PlayerId};

const BEAR: &str = "00000000-0000-4000-8000-000000000d91";
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000000d91","name":"Generic Bear","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","oracle_text":"","keywords":[],"power":"2","toughness":"2"}"#;

fn grow(engine: &mut MagicEngine, cards: &[ObjectId]) -> usize {
    let references: Vec<ObjectReference> =
        cards.iter().copied().map(ObjectReference::Live).collect();
    let mut mutations = Vec::new();
    plan(
        engine,
        &references,
        &PerpetualRequest::PowerToughness {
            power: GameInt::new(1),
            toughness: GameInt::new(1),
        },
        &mut mutations,
    )
    .expect("plan");
    let count = mutations.len();
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(900),
        actor: ActorId(1),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: CommandOrigin::System,
    };
    let outcome = engine.commit(meta, RulesSource::Rule(RuleTag(999)), mutations);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    count
}

fn recorded(engine: &MagicEngine, object: ObjectId) -> bool {
    engine
        .state
        .objects()
        .get(object)
        .is_some_and(|state| perpetual::power_toughness(&state.designations).is_some())
}

#[test]
fn an_opponent_cannot_tell_which_card_in_a_hand_has_a_perpetual_record() {
    let engine = engine_with_card_source_and_opening(
        MatchId(*b"perpetual-hidden"),
        CARDS,
        &[BEAR; 10],
        &[BEAR; 10],
        2,
    );
    let hand = engine.location(ZoneKind::Hand, Some(PlayerId(1)));
    let cards: Vec<ObjectId> = engine.objects_in(hand).to_vec();
    assert_eq!(cards.len(), 2);
    let [mut first, mut second] = [engine.clone(), engine];
    assert_eq!(grow(&mut first, &cards[..1]), 1);
    assert_eq!(grow(&mut second, &cards[1..]), 1);
    assert!(recorded(&first, cards[0]) && !recorded(&first, cards[1]));
    assert!(recorded(&second, cards[1]) && !recorded(&second, cards[0]));
    assert_eq!(
        first
            .semantic_reference_graph(PlayerId(2))
            .expect("opponent graph"),
        second
            .semantic_reference_graph(PlayerId(2))
            .expect("opponent graph"),
    );
}

#[test]
fn the_owner_sees_the_record_and_a_root_from_that_view_holds_it() {
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"perpetual-owner1"),
        CARDS,
        &[BEAR; 10],
        &[BEAR; 10],
        2,
    );
    let hand = engine.location(ZoneKind::Hand, Some(PlayerId(1)));
    let cards: Vec<ObjectId> = engine.objects_in(hand).to_vec();
    assert_eq!(grow(&mut engine, &cards[1..]), 1);

    let graph = engine
        .semantic_reference_graph(PlayerId(1))
        .expect("owner graph");
    let records: Vec<usize> = graph
        .recipient_hand
        .iter()
        .map(|card| card.perpetual.len())
        .filter(|rows| *rows > 0)
        .collect();
    // One card of two states power and toughness.
    assert_eq!(records, vec![2]);
    let opponent = engine
        .semantic_reference_graph(PlayerId(2))
        .expect("opponent graph");
    assert!(opponent.visible_other_hands.is_empty());

    let mut hypothesis = crate::SemanticRootHypothesis {
        rights: engine.recipient_hidden_rights(PlayerId(1)).expect("rights"),
        ..crate::SemanticRootHypothesis::default()
    };
    for player in engine.players() {
        let (library, hand) = engine.hidden_zone_cards(player);
        hypothesis.libraries.insert(player, library);
        hypothesis.hands.insert(player, hand);
    }
    hypothesis.hands.insert(
        PlayerId(1),
        graph
            .recipient_hand
            .iter()
            .map(|card| card.definition)
            .collect(),
    );
    let root = crate::HypotheticalPosition::from_recipient_graph(
        engine.card_pack().clone(),
        &graph,
        &hypothesis,
        [0x43; 32],
    )
    .expect("root");
    assert_eq!(
        root.recipient_graph(PlayerId(1)).expect("root graph"),
        graph
    );
}

#[test]
fn one_record_among_a_thousand_cards_follows_only_its_card() {
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"perpetual-scale1"),
        CARDS,
        &vec![BEAR; 1_000],
        &[BEAR; 8],
        0,
    );
    let library = engine.location(ZoneKind::Library, Some(PlayerId(1)));
    let cards: Vec<ObjectId> = engine.objects_in(library).to_vec();
    assert_eq!(cards.len(), 1_000);
    assert_eq!(grow(&mut engine, &cards[500..501]), 1);
    let written = cards
        .iter()
        .filter(|card| {
            engine
                .state
                .objects()
                .get(**card)
                .is_some_and(|state| !state.designations.is_empty())
        })
        .count();
    assert_eq!(written, 1);

    move_batch_to_zone(
        &mut engine,
        &cards,
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        901,
    );
    let hand = engine.location(ZoneKind::Hand, Some(PlayerId(1)));
    let moved: Vec<ObjectId> = engine.objects_in(hand).to_vec();
    let changed: Vec<ObjectId> = moved
        .iter()
        .copied()
        .filter(|card| recorded(&engine, *card))
        .collect();
    assert_eq!((moved.len(), changed.len()), (1_000, 1));
    let current = engine.current_characteristics(changed[0]).expect("card");
    assert_eq!(current.power.map(vizier_core::CheckedI64::get), Some(3));
    assert_eq!(current.toughness.map(vizier_core::CheckedI64::get), Some(3));

    // A set of a thousand writes one row each.
    assert_eq!(grow(&mut engine, &moved), 1_000);
}
