//! Event-time disclosure for a whole hand returned to one library. A remembered
//! or revealed face alone does not identify a secretly selected subset.

use super::{BTreeMap, MagicEngine, zone_batch};
use crate::recipient::knowledge::KnowledgeChange;
use crate::recipient::knowledge_batch::{KnowledgeRecord, RecipientKnowledge};
use crate::state::{MagicEventKind, ZoneKind};
use vizier_content_magic::CardDefId;
use vizier_core::{ObjectId, PlayerId};

pub(in crate::game) fn departures(
    engine: &MagicEngine,
    viewer: PlayerId,
    kind: &MagicEventKind,
) -> BTreeMap<ObjectId, CardDefId> {
    let mut disclosed = BTreeMap::new();
    for owner in returned_hands(engine, kind) {
        let hand = engine.location(ZoneKind::Hand, Some(owner)).region;
        for (_, object, definition) in engine.retained_region_definitions(viewer, hand) {
            disclosed.insert(object, definition);
        }
    }
    disclosed
}

/// Membership learned earlier stays known after its visibility grant expires.
/// A public whole-hand transfer moves those floors as a group. Never associate
/// remembered definitions with native object IDs or the chooser's secret order.
pub(in crate::game) fn remembered(
    engine: &MagicEngine,
    kind: &MagicEventKind,
    knowledge: &RecipientKnowledge,
    departures: &BTreeMap<ObjectId, CardDefId>,
) -> Vec<KnowledgeRecord> {
    let mut records = Vec::new();
    for owner in returned_hands(engine, kind) {
        let Some(hand) = knowledge.hand(owner) else {
            continue;
        };
        let mut disclosed = BTreeMap::<CardDefId, u32>::new();
        for object in engine.objects_in(engine.location(ZoneKind::Hand, Some(owner))) {
            if let Some(definition) = departures.get(object) {
                *disclosed.entry(*definition).or_default() += 1;
            }
        }
        let hand = hand.record();
        for (definition, minimum) in &hand.minimum {
            let guaranteed = minimum.saturating_sub(hand.withdrawn);
            let additional =
                guaranteed.saturating_sub(disclosed.get(definition).copied().unwrap_or(0));
            if additional > 0 {
                records.push(KnowledgeRecord::Library {
                    owner,
                    change: KnowledgeChange::InsertedMembers {
                        definition: *definition,
                        count: additional,
                    },
                });
            }
        }
    }
    records
}

fn returned_hands(engine: &MagicEngine, kind: &MagicEventKind) -> Vec<PlayerId> {
    let Some(batch) = zone_batch(kind) else {
        return Vec::new();
    };
    let game = engine.active_game();
    if batch.game != game.id {
        return Vec::new();
    }
    game.players
        .values()
        .filter_map(|player| {
            let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(player.id)));
            if hand.is_empty() {
                return None;
            }
            let returns = batch
                .transitions
                .iter()
                .filter(|transition| transition.from.location.region == player.regions.hand)
                .collect::<Vec<_>>();
            (returns.len() == hand.len()
                && returns.iter().all(|transition| {
                    transition.from.location.container.is_none()
                        && matches!(transition.successors.as_slice(), [successor]
                    if successor.object.game == game.id
                    && successor.to.location.region == player.regions.library
                    && successor.to.location.container.is_none())
                }))
            .then_some(player.id)
        })
        .collect()
}
