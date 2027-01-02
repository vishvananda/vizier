use super::*;
use crate::SemanticRegionHandle;
use crate::recipient::{
    CURSOR_SCHEMA, ObservationCursor, ObservationHeader, Position, StreamScope,
};
use vizier_core::Hash256;

const P1: PlayerId = PlayerId(1);
const P2: PlayerId = PlayerId(2);

fn card(index: u32) -> CardDefId {
    CardDefId::from_index(index)
}

fn location(region: u64) -> SemanticLocation {
    SemanticLocation {
        region: SemanticRegionHandle(region),
        container: None,
    }
}

fn scope() -> StreamScope {
    StreamScope {
        session: [7; 16],
        recipient: P2,
        rules: Hash256::ZERO,
        content: Hash256::ZERO,
        schema: CURSOR_SCHEMA,
    }
}

/// Both libraries hold three cards; both hands are empty. The first library
/// is known from the top as 1, 2, 1.
fn knowledge() -> RecipientKnowledge {
    let head = Position {
        sequence: 0,
        digest: Hash256::ZERO,
    };
    let mut knowledge = RecipientKnowledge::fresh(
        ObservationCursor::new(scope(), head).unwrap(),
        &[
            (P1, location(11), 3, location(12), 0),
            (P2, location(21), 3, location(22), 0),
        ],
    )
    .unwrap();
    let positions = [(0, 1), (1, 2), (2, 1)]
        .map(|(position, definition)| {
            library(
                P1,
                KnowledgeChange::Position {
                    position,
                    definition: card(definition),
                },
            )
        })
        .to_vec();
    assert_eq!(apply(&mut knowledge, positions), Ok(true));
    knowledge
}

fn apply(
    knowledge: &mut RecipientKnowledge,
    records: Vec<KnowledgeRecord>,
) -> Result<bool, BatchError> {
    let batch = KnowledgeBatch(records);
    let header =
        ObservationHeader::for_payload(scope(), knowledge.cursor().record().head, &batch).unwrap();
    knowledge.apply_batch(header, &batch)
}

const fn library(owner: PlayerId, change: KnowledgeChange) -> KnowledgeRecord {
    KnowledgeRecord::Library { owner, change }
}

const fn withdraw(owner: PlayerId, disclosed: Option<CardDefId>) -> KnowledgeRecord {
    library(
        owner,
        KnowledgeChange::Withdraw {
            position: 0,
            disclosed,
        },
    )
}

const fn enter(owner: PlayerId, from: PlayerId) -> KnowledgeRecord {
    KnowledgeRecord::Hand {
        owner,
        change: KnowledgeChange::Enter { disclosed: None },
        library: Some(from),
    }
}

#[test]
fn a_draw_after_a_mill_pairs_with_its_own_withdrawal() {
    let mut knowledge = knowledge();
    // The known top card is milled, then the next one is drawn.
    let records = vec![
        withdraw(P1, Some(card(1))),
        withdraw(P1, None),
        enter(P1, P1),
    ];
    assert_eq!(apply(&mut knowledge, records), Ok(true));
    let hand = knowledge.hand(P1).unwrap().record();
    assert_eq!(hand.minimum, BTreeMap::from([(card(2), 1)]));
    let library = knowledge.library(P1).unwrap();
    assert_eq!(library.record().withdrawn, 0);
    assert!(library.permits_order(&[card(1)]));
    assert!(!library.permits_order(&[card(2)]));
}

#[test]
fn an_unpositioned_selection_does_not_infer_the_remembered_top_card() {
    let mut knowledge = knowledge();
    assert_eq!(
        apply(
            &mut knowledge,
            vec![
                library(
                    P1,
                    KnowledgeChange::WithdrawUnpositioned { disclosed: None }
                ),
                enter(P1, P1),
            ]
        ),
        Ok(true)
    );
    assert!(knowledge.hand(P1).unwrap().record().minimum.is_empty());
    assert!(knowledge.library(P1).unwrap().record().positions.is_empty());
    assert_eq!(knowledge.library(P1).unwrap().record().withdrawn, 1);
    // Later public departure can attribute the chosen definition, not its old
    // private index. Both possible selected definitions remain valid.
    for definition in [card(1), card(2)] {
        let mut selected = knowledge.clone();
        assert_eq!(
            apply(
                &mut selected,
                vec![KnowledgeRecord::Hand {
                    owner: P1,
                    change: KnowledgeChange::Leave {
                        disclosed: Some(definition)
                    },
                    library: None,
                }]
            ),
            Ok(true)
        );
        assert_eq!(selected.library(P1).unwrap().record().withdrawn, 0);
    }
}

#[test]
fn what_is_still_shown_returns_to_a_memory_that_lost_it() {
    let shown = knowledge();
    let mut memory = shown.clone();
    assert!(memory.still_shown(&shown).is_empty());
    assert_eq!(
        apply(
            &mut memory,
            vec![library(P1, KnowledgeChange::ConcealedChosenOrder)]
        ),
        Ok(true)
    );
    assert!(!memory.covers(&shown));
    let records = memory.still_shown(&shown);
    // The members were never lost, only their places.
    assert_eq!(records.len(), 3);
    assert_eq!(apply(&mut memory, records), Ok(true));
    assert!(memory.covers(&shown));
    assert_eq!(memory.library(P1), shown.library(P1));
}

#[test]
fn an_entry_pairs_only_with_the_adjacent_withdrawal_of_its_library() {
    let mut knowledge = knowledge();
    let records = vec![
        withdraw(P1, None),
        library(P2, KnowledgeChange::RandomizeOrder),
        enter(P1, P1),
        withdraw(P1, None),
        enter(P1, P2),
    ];
    assert_eq!(apply(&mut knowledge, records), Ok(true));
    let hand = knowledge.hand(P1).unwrap().record();
    assert_eq!(hand.count, 2);
    assert!(hand.minimum.is_empty());
}

#[test]
fn a_contradictory_record_rolls_back_the_whole_batch() {
    let mut knowledge = knowledge();
    let before = knowledge.clone();
    let empty_hand = KnowledgeRecord::Hand {
        owner: P2,
        change: KnowledgeChange::Leave { disclosed: None },
        library: None,
    };
    let records = vec![withdraw(P1, None), enter(P1, P1), empty_hand];
    assert!(matches!(
        apply(&mut knowledge, records),
        Err(BatchError::Knowledge(_))
    ));
    assert_eq!(knowledge, before);
    let stranger = vec![withdraw(P1, None), withdraw(PlayerId(3), None)];
    assert_eq!(
        apply(&mut knowledge, stranger),
        Err(BatchError::UnknownPlayer)
    );
    assert_eq!(knowledge, before);
}
