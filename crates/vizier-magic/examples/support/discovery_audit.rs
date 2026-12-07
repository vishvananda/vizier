//! Both recipients cross the real codec; independent roots never search.
use std::collections::BTreeMap;
use vizier_content_magic::CardDefId;
use vizier_core::{Hash256, PlayerId};
use vizier_magic::bot_search::BotMatchContext;
use vizier_magic::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic::state::ZoneKind;
use vizier_magic::{
    CardPack, HypotheticalPosition, MagicEngine, PlayerView, RecipientHypothesisSource,
    SemanticHiddenCardSlot, SemanticIncarnation, SemanticLocation, SemanticOpaqueFaceDown,
    SemanticReferenceGraph, SemanticRegionHandle, SemanticRootHypothesis,
    SemanticRowRepresentation, SemanticSnapshotHandle, ViewerProjection,
};

use super::report::Failure;

#[path = "discovery_audit_truth.rs"]
mod truth;

pub struct Audit {
    pub views: BTreeMap<PlayerId, PlayerView>,
    pub actor_root: Option<HypotheticalPosition>,
}

pub fn capture(
    live: &MagicEngine,
    pack: &CardPack,
    player: PlayerId,
    projection: &mut ViewerProjection,
) -> Result<PlayerView, Failure> {
    let cursor = ObservationCursor::new(
        StreamScope {
            session: live.match_id().0,
            recipient: player,
            rules: pack.ruleset().hash(),
            content: pack.canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .map_err(|error| Failure::new("cursor", error))?;
    vizier_magic::fault_capture::arm();
    let exported = live.player_view(projection, cursor, |owner, kind| {
        Some(SemanticLocation {
            region: SemanticRegionHandle(u64::from(owner.0) * 10 + kind as u64 + 1),
            container: None,
        })
    });
    let notes = vizier_magic::fault_capture::notes();
    vizier_magic::fault_capture::disarm();
    let view = exported.map_err(|error| {
        let mut failure = Failure::new("export", error);
        failure.subject = notes.subject;
        failure.player = Some(player.0);
        failure
    })?;
    let context = BotMatchContext::for_recipient(live, player, true)
        .map_err(|error| Failure::new("deck_context", error))?;
    let view = view
        .with_deck_context(pack, context)
        .map_err(|error| Failure::new("deck_context", error))?;
    let bytes = vizier_magic_wire::encode_player_view(&view)
        .map_err(|error| Failure::new("encode", error))?;
    let decoded = vizier_magic_wire::decode_player_view(&bytes, pack)
        .map_err(|error| Failure::new("decode", error))?;
    if decoded != view {
        return Err(Failure::new("round_trip", "permitted facts changed"));
    }
    Ok(decoded)
}

pub fn audit(
    live: &MagicEngine,
    pack: &CardPack,
    projections: &mut BTreeMap<PlayerId, ViewerProjection>,
    seed: [u8; 32],
) -> Result<Audit, Failure> {
    let actor = HypotheticalPosition::from_engine(live.clone()).actor();
    let mut views = BTreeMap::new();
    let mut actor_root = None;
    for player in live.players() {
        let view = capture(
            live,
            pack,
            player,
            projections
                .entry(player)
                .or_insert_with(|| ViewerProjection::for_player_view(player, 1)),
        )?;
        let graph = view.recipient().graph();
        // Waiting on somebody else's private choice is an explicit refusal,
        // not an actor-root failure and never an excuse to skip view export.
        if !graph.is_private_wait_for(player) {
            let root = rebuild(live, pack, &view, seed).map_err(|mut failure| {
                failure.player = Some(player.0);
                failure.view = Some(Box::new(view.clone()));
                failure.source_card = view
                    .view()
                    .decision_source
                    .as_ref()
                    .and_then(|source| pack.name_for_definition(source.definition))
                    .map(str::to_owned);
                failure
            })?;
            if player == actor {
                actor_root = Some(root);
            }
        }
        views.insert(player, view);
    }
    Ok(Audit { views, actor_root })
}

pub fn rebuild(
    live: &MagicEngine,
    pack: &CardPack,
    view: &PlayerView,
    seed: [u8; 32],
) -> Result<HypotheticalPosition, Failure> {
    let decks: BTreeMap<PlayerId, Vec<CardDefId>> = view
        .deck_context()
        .ok_or_else(|| Failure::new("deck_context", "missing declared decks"))?
        .declared()
        .map_err(|error| Failure::new("deck_context", error))?;
    let request = view.recipient().search_request(&decks, &[], 1, seed);
    let mut truth = decks
        .sample_root(pack, request.graph, request.knowledge, request.rights, seed)
        .map_err(|error| Failure::new("hypothesis", error))?;
    // Native hidden identities are used only by the diagnostic reference.
    truth.drawn_hand_slots.clear();
    for player in live.players() {
        let (library, hand) = live.hidden_zone_cards(player);
        truth.libraries.insert(player, library);
        truth.hands.insert(player, hand);
    }
    truth::reconcile(pack, view.recipient().graph(), &mut truth)
        .map_err(|error| Failure::new("hypothesis", error))?;
    let root =
        HypotheticalPosition::from_recipient_graph(pack.clone(), request.graph, &truth, seed)
            .map_err(|error| Failure::new("root", error))?;
    let exported = root
        .recipient_graph(request.graph.viewer)
        .map_err(|error| Failure::new("root_export", error))?;
    if exported != *request.graph {
        return Err(Failure::new("root_round_trip", "recipient graph changed"));
    }
    // Also admit a independently sampled legal world; never use it as the
    // native oracle for an outcome that depends on hidden cards or randomness.
    let sampled = decks
        .sample_root(pack, request.graph, request.knowledge, request.rights, seed)
        .map_err(|error| Failure::new("hypothesis", error))?;
    HypotheticalPosition::from_recipient_graph(pack.clone(), request.graph, &sampled, seed)
        .map_err(|error| Failure::new("sampled_root", error))?;
    Ok(root)
}
