//! A replaced draw creates an object rather than moving a library card.
//! Both recipient knowledge streams must retain the new hand count without
//! recording a library withdrawal or revealing the opponent's chosen card.

use super::*;
use crate::recipient::knowledge::KnowledgeChange;
use crate::recipient::knowledge_batch::{KnowledgeBatch, KnowledgeRecord, RecipientKnowledge};
use crate::recipient::{ObservationCursor, ObservationHeader, Position, StreamScope};

fn cursor(engine: &MagicEngine, viewer: PlayerId) -> ObservationCursor {
    ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: viewer,
            rules: engine.card_pack().ruleset().hash(),
            content: engine.card_pack().canonical_hash(),
            schema: crate::recipient::CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: vizier_core::Hash256::ZERO,
        },
    )
    .unwrap()
}

fn export(engine: &MagicEngine, viewer: PlayerId) -> RecipientKnowledge {
    engine
        .recipient_knowledge_export(viewer, cursor(engine, viewer), |player, kind| {
            Some(crate::SemanticLocation {
                region: crate::SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap()
}

fn replaced_draw_records(choice: usize) -> [KnowledgeBatch; 2] {
    let (mut engine, mut driver, _, decision) = pending_choice();
    let mut knowledge = [PlayerId(1), PlayerId(2)].map(|viewer| export(&engine, viewer));
    let component = decision.candidates[choice];
    let definition = engine.state.components.get(component).unwrap().definition;
    let base = crate::game::recipient_committed_replay::capture_engine(&engine);
    let before_batches = engine.batches().len();
    driver.commit(
        &mut engine,
        decision.player,
        decision.choose(component).unwrap(),
    );
    let batches = &engine.batches()[before_batches..];
    assert_eq!(batches.len(), 1);
    [PlayerId(1), PlayerId(2)].map(|viewer| {
        let records = engine
            .recipient_knowledge_batch(viewer, &batches[0])
            .unwrap();
        assert_eq!(
            base.capture_recipient_knowledge_batch(viewer, &batches[0])
                .unwrap(),
            records,
        );
        let index = usize::try_from(viewer.0 - 1).unwrap();
        let current = &mut knowledge[index];
        let before_library = current.library(PlayerId(1)).unwrap().clone();
        let header = ObservationHeader::for_payload(
            current.cursor().record().scope,
            current.cursor().record().head,
            &records,
        )
        .unwrap();
        assert_eq!(current.apply_batch(header, &records), Ok(true));
        let after = export(&engine, viewer);
        assert_eq!(current.hand(PlayerId(1)), after.hand(PlayerId(1)));
        assert_eq!(current.library(PlayerId(1)), Some(&before_library));
        assert_eq!(
            records,
            KnowledgeBatch(vec![KnowledgeRecord::Hand {
                owner: PlayerId(1),
                change: KnowledgeChange::Enter {
                    disclosed: (viewer == PlayerId(1)).then_some(definition),
                },
                library: None,
            }])
        );
        records
    })
}

#[test]
fn replaced_draw_creation_updates_both_recipient_knowledge_streams() {
    let first = replaced_draw_records(0);
    let second = replaced_draw_records(1);
    assert_ne!(first[0], second[0]);
    assert_eq!(first[1], second[1]);
}
