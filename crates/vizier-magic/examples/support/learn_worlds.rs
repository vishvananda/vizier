//! Worlds dealt to a view's search other than a fresh sample: the hidden
//! cards a seat's last search dealt, carried to its next, and -- for
//! diagnostics only -- the game's real hidden cards.

use std::collections::BTreeMap;

use vizier_content_magic::CardDefId;
use vizier_core::{MatchId, PlayerId};
use vizier_magic::bot_search::{BeliefSearchReport, SearchLimits};
use vizier_magic::{CardPack, MagicEngine, ViewerProjection};

use super::game::{PLAYERS, SeatEvaluator, capture_view};

/// Deals a seat the hidden cards it dealt its last world, moved on by the
/// draws since, while they still fit what its view shows; a fresh sample
/// otherwise. A world that agrees with the one before lets a search read
/// back positions an earlier search reached. The carried deal must leave the
/// seat's own hand as its view shows it and build a root from the view's
/// graph, or the fresh sample is used.
pub(crate) struct CarriedSource<'a> {
    pub(crate) decks: &'a BTreeMap<PlayerId, Vec<CardDefId>>,
    pub(crate) carried: std::cell::RefCell<Option<vizier_magic::SemanticRootHypothesis>>,
    pub(crate) reused: std::cell::Cell<bool>,
}

impl vizier_magic::RecipientHypothesisSource for CarriedSource<'_> {
    fn sample_root(
        &self,
        pack: &CardPack,
        graph: &vizier_magic::SemanticReferenceGraph,
        knowledge: &vizier_magic::recipient::knowledge_batch::RecipientKnowledge,
        rights: &BTreeMap<PlayerId, vizier_magic::SemanticHiddenRights>,
        seed: [u8; 32],
    ) -> Result<vizier_magic::SemanticRootHypothesis, vizier_magic::SimulationError> {
        let fresh = self
            .decks
            .sample_root(pack, graph, knowledge, rights, seed)?;
        let carried = self
            .carried
            .borrow()
            .as_ref()
            .and_then(|carried| carry(carried, &fresh, pack, graph));
        self.reused.set(carried.is_some());
        let chosen = carried.unwrap_or(fresh);
        *self.carried.borrow_mut() = Some(chosen.clone());
        Ok(chosen)
    }
}

/// `carried` reconciled with `fresh`: each player's hidden cards are what
/// the fresh deal says they are -- with exact lists that multiset is
/// determined, so cards that became public leave the carried deal, hand first,
/// and cards that went back into hiding join its library -- and every card
/// the view did not force out stays where it was. Hands take cards from the
/// library's top, or return them there, to reach the fresh deal's sizes; the
/// seat's own hand is its view's, in its view's order.
fn carry(
    carried: &vizier_magic::SemanticRootHypothesis,
    fresh: &vizier_magic::SemanticRootHypothesis,
    pack: &CardPack,
    graph: &vizier_magic::SemanticReferenceGraph,
) -> Option<vizier_magic::SemanticRootHypothesis> {
    let why = |reason: &str| {
        if std::env::var_os("VIZIER_CARRY_TRACE").is_some() {
            eprintln!("CARRY refused: {reason}");
        }
    };
    if !fresh.hidden_successors.is_empty() || !fresh.opaque_cards.is_empty() {
        why("hidden successors or opaque cards");
        return None;
    }
    let mut next = fresh.clone();
    // The fresh deal's guesses at which hand slot each redacted draw took
    // index its own hands; a draw may be left unassigned instead.
    next.drawn_hand_slots.clear();
    for (player, hand) in &fresh.hands {
        let library = fresh.libraries.get(player)?;
        let mut wanted = BTreeMap::<CardDefId, usize>::new();
        let own = *player == graph.viewer;
        let hidden = if own {
            library.iter().collect::<Vec<_>>()
        } else {
            hand.iter().chain(library).collect()
        };
        for card in hidden {
            *wanted.entry(*card).or_default() += 1;
        }
        let mut keep = |cards: &[CardDefId]| {
            cards
                .iter()
                .filter(|card| {
                    wanted.get_mut(card).is_some_and(|count| {
                        let kept = *count > 0;
                        *count = count.saturating_sub(usize::from(kept));
                        kept
                    })
                })
                .copied()
                .collect::<Vec<_>>()
        };
        let old_hand = if own {
            Vec::new()
        } else {
            carried.hands.get(player)?.clone()
        };
        let mut kept_hand = keep(&old_hand);
        let mut kept_library = keep(carried.libraries.get(player)?);
        for (card, count) in wanted {
            kept_library.extend(std::iter::repeat_n(card, count));
        }
        if own {
            next.hands.insert(*player, hand.clone());
        } else {
            while kept_hand.len() < hand.len() && !kept_library.is_empty() {
                kept_hand.push(kept_library.remove(0));
            }
            while kept_hand.len() > hand.len() {
                kept_library.insert(0, kept_hand.pop()?);
            }
            next.hands.insert(*player, kept_hand);
        }
        if kept_library.len() != library.len() {
            why("a hidden zone's size cannot be reached");
            return None;
        }
        next.libraries.insert(*player, kept_library);
    }
    if let Err(error) =
        MagicEngine::from_semantic_graph(MatchId([0; 16]), [0; 32], pack.clone(), graph, &next)
    {
        why(&format!("root refused: {error:?}"));
        return None;
    }
    Some(next)
}

/// Searches `actor`'s decision from its player view, one world dealt the
/// game's real hidden cards, so a root built from the view can be profiled
/// against the live game's own search of the very same position.
pub(crate) fn search_view_truth<E: SeatEvaluator>(
    engine: &MagicEngine,
    pack: &CardPack,
    actor: PlayerId,
    evaluator: &E,
    (limits, decision_horizon): (SearchLimits, bool),
) -> Result<BeliefSearchReport<vizier_magic::SimulationDecision>, String> {
    let seat = capture_view(
        engine,
        pack,
        actor,
        ViewerProjection::for_player_view(actor, 1),
    )?;
    let decks = seat
        .view
        .deck_context()
        .ok_or("view: no deck context")?
        .declared()
        .map_err(|error| format!("view decks: {error:?}"))?;
    if std::env::var_os("VIZIER_POSITION_NAMES").is_some() {
        let graph = seat.view.recipient().graph();
        for row in graph
            .battlefield
            .iter()
            .chain(graph.zones.iter().flat_map(|zone| &zone.cards))
        {
            let name = row
                .representation
                .card_definition()
                .and_then(|card| pack.name_for_definition(card));
            let tapped = row.permanent.as_ref().map(|permanent| permanent.tapped);
            println!(
                "  {:?} {name:?} owner {:?} tapped {tapped:?}",
                row.handle, row.owner
            );
        }
        for card in &graph.recipient_hand {
            println!(
                "  hand {:?} {:?}",
                card.handle,
                pack.name_for_definition(card.definition)
            );
        }
    }
    let truth = TruthSource {
        decks: &decks,
        engine,
    };
    // `VIZIER_POSITION_SEED=GAME:DECISION` samples the world as that game's
    // search of that decision did, instead of dealing the real hidden cards.
    let sampled = std::env::var("VIZIER_POSITION_SEED")
        .ok()
        .and_then(|value| {
            let (game, decision) = value.split_once(':')?;
            let mut seed = [0_u8; 32];
            seed[..8].copy_from_slice(&game.parse::<u64>().ok()?.to_le_bytes());
            seed[8..16].copy_from_slice(&decision.parse::<u64>().ok()?.to_le_bytes());
            Some(seed)
        });
    let source: &dyn vizier_magic::RecipientHypothesisSource =
        if sampled.is_some() { &decks } else { &truth };
    // `VIZIER_POSITION_WORLDS` searches that many sampled worlds at once.
    let worlds = std::env::var("VIZIER_POSITION_WORLDS")
        .ok()
        .and_then(|worlds| worlds.parse().ok())
        .unwrap_or(1);
    let mut request =
        seat.view
            .recipient()
            .search_request(source, &[], worlds, sampled.unwrap_or([9; 32]));
    request.decision_horizon = decision_horizon;
    request.quick_order = std::env::var_os("VIZIER_POSITION_SETTLED").is_none();
    let mut table = vizier_magic::bot_search::ProofTable::default();
    vizier_magic::semantic_belief_search_evaluated(pack, &request, limits, &mut table, evaluator)
        .map_err(|error| format!("{error}"))
}

/// Deals a root the game's real hidden cards, for diagnostics only.
struct TruthSource<'a> {
    decks: &'a BTreeMap<PlayerId, Vec<CardDefId>>,
    engine: &'a MagicEngine,
}

impl vizier_magic::RecipientHypothesisSource for TruthSource<'_> {
    fn sample_root(
        &self,
        pack: &CardPack,
        graph: &vizier_magic::SemanticReferenceGraph,
        knowledge: &vizier_magic::recipient::knowledge_batch::RecipientKnowledge,
        rights: &BTreeMap<PlayerId, vizier_magic::SemanticHiddenRights>,
        seed: [u8; 32],
    ) -> Result<vizier_magic::SemanticRootHypothesis, vizier_magic::SimulationError> {
        let mut dealt = self
            .decks
            .sample_root(pack, graph, knowledge, rights, seed)?;
        dealt.drawn_hand_slots.clear();
        for player in PLAYERS {
            let (library, hand) = self.engine.hidden_zone_cards(player);
            dealt.libraries.insert(player, library);
            dealt.hands.insert(player, hand);
        }
        Ok(dealt)
    }
}
