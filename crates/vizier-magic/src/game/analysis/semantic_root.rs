//! Builds an independent root from a recipient's reference graph and a
//! hypothesis for what the graph leaves hidden. Public state is staged through
//! the production reducer and nothing is replayed from its cause. This owner
//! covers players, battlefield rows, public zones, hidden zones, the stack's
//! spells and activated abilities, the turn state, priority window and
//! retained combat, stored relations, retained card snapshots and ability
//! occurrences, the recipient's hidden rights, triggered abilities on the
//! stack, effects, and supported pending decisions.
#![forbid(clippy::wildcard_enum_match_arm)]
#[path = "semantic_root_trigger_copy.rs"]
mod trigger_copy;
use std::collections::BTreeMap;
#[path = "semantic_root_captures.rs"]
mod captures;
#[path = "semantic_cost_root.rs"]
mod cost_root;
#[path = "semantic_root_derived.rs"]
mod derived;
#[path = "semantic_root_designations.rs"]
mod designations;
#[path = "semantic_root_draws.rs"]
mod draws;
use pending::venture::history as dungeon;
#[path = "semantic_root_foretell.rs"]
mod foretell;
#[path = "semantic_root_hand.rs"]
mod hand;
#[path = "semantic_root_histories.rs"]
mod histories;
#[path = "semantic_root_inherent.rs"]
mod inherent;
#[path = "semantic_root_inspection.rs"]
mod inspection;
#[path = "semantic_root_library_cast_sources.rs"]
mod library_cast_sources;
#[path = "semantic_root_melded.rs"]
mod melded;
#[path = "semantic_root_mutated.rs"]
mod mutated;
#[path = "semantic_root_opaque.rs"]
mod opaque;
#[path = "semantic_root_placement.rs"]
mod placement;
use placement::place;
#[path = "semantic_root_conjure.rs"]
mod conjure;
use conjure::HiddenConjuredCards;
#[path = "semantic_root_opening.rs"]
mod opening;
#[path = "semantic_root_pending.rs"]
pub(super) mod pending;
#[path = "semantic_root_players.rs"]
mod players;
#[path = "semantic_root_resolving.rs"]
mod resolving;
#[path = "semantic_root_retained.rs"]
mod retained;
#[path = "semantic_root_revealed_cost.rs"]
mod revealed_cost;
#[path = "semantic_root_setup.rs"]
mod setup;
use setup::{finish_setup, setup_error};
#[path = "semantic_root_standing_damage.rs"]
mod standing_damage;
#[path = "semantic_root_trigger_order.rs"]
mod trigger_order;
use super::{SemanticObjectState, SemanticReferenceGraph};
use crate::game::semantic_setup::SemanticSetup;
use crate::state::MagicEventKind;
use crate::state::{
    BandId, CombatId, CombatMapper, GameInt, LastKnownId, ManaUnit, ObjectReference, ObjectRole,
    PlayerParticipation, PlayerTurnUsage, RegionPlacement, RulesSource, Timestamp, TurnId,
    TurnMapper, ZoneChangeRequest, ZoneKind,
};
use crate::{
    AnalysisHandle, CardPack, MagicEngine, SemanticAbilityHandle, SemanticBandHandle,
    SemanticCombatHandle, SemanticCostSource, SemanticEffectBinder, SemanticEvent,
    SemanticIncarnation, SemanticObjectReference, SemanticParticipation, SemanticSnapshotHandle,
    SemanticTimestamp, SemanticTurn, SimulationError, reconstruct_object_placement,
};
use derived::set_row_face;
use designations::root_designations;
use players::player_events;
use vizier_content_magic::CardDefId;
use vizier_core::{EventSeq, MatchId, ObjectId, PlayerId};
/// What the reference graph leaves hidden, chosen consistently with the
/// recipient's knowledge: each player's library from the top and hand,
/// another player's outside-game inventory; an opaque public card's physical
/// definition; each retained snapshot's hypothesized successor; and hidden cards the recipient
/// currently has a right to see.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SemanticRootHypothesis {
    /// Verified by the authenticated delivery owner independently of graph claims.
    pub object_coin_receipt: Option<crate::AdmittedObjectCoinReceipt>,
    pub called_coin_receipt: Option<crate::AdmittedCalledCoinReceipt>,
    pub library_mill_receipt: Option<crate::AdmittedLibraryMillReceipt>,
    pub milled_selection_receipt: Option<crate::AdmittedMilledSelectionReceipt>,
    pub libraries: BTreeMap<PlayerId, Vec<CardDefId>>,
    pub hands: BTreeMap<PlayerId, Vec<CardDefId>>,
    /// Root-only guesses assigning an opponent's redacted draw ordinal to a
    /// slot in that opponent's current sampled hand. Unassigned draws may
    /// have left the hand; neither case is exported to the recipient.
    pub drawn_hand_slots: BTreeMap<PlayerId, BTreeMap<u32, u32>>,
    /// Root-only prior answers in the current multiplayer round/procedure.
    /// Keys are native plan ordinals, never recipient handles or facts.
    pub concealed_group_answers: BTreeMap<u32, SemanticConcealedGroupAnswer>,
    /// Root-only topdeck orders for concealed buffered placements, keyed by the
    /// validating native placement ordinal and expressed in sampled hand slots.
    pub concealed_discard_placements: BTreeMap<u32, SemanticConcealedDiscardPlacement>,
    /// Explicit broad proposal for unspecified concealed groups and placements. Its
    /// RNG domain is separate from hidden allocation and the match RNG. None
    /// refuses a missing answer rather than assuming a player declined.
    pub concealed_group_seed: Option<[u8; 32]>,
    /// The record of a pause inside a resolution that holds objects the
    /// recipient may not see. None refuses such a pause.
    ///
    /// Search cannot fill this yet. The recipient graph of such a pause holds
    /// no wait, visit or answer. The `PlayerView` would need that skeleton and,
    /// for each face-down set, its owner, zone and count (rule 101.4a), and a
    /// hypothesis would need the filter of each choice to sample the set.
    pub concealed_progress: Option<crate::SemanticConcealedProgress>,
    /// Other players' outside-game inventory, in hypothesized registered
    /// order. An optional own entry must match the graph's exact multiset.
    pub outside_game: BTreeMap<PlayerId, Vec<CardDefId>>,
    /// A hidden physical card assigned to each recipient-opaque public row.
    /// Never part of the recipient graph or the match-player export.
    pub opaque_cards: BTreeMap<AnalysisHandle, CardDefId>,
    pub successors: BTreeMap<SemanticSnapshotHandle, AnalysisHandle>,
    /// Root-only oldest-first order for distinct departed incarnations that
    /// share a current physical successor. Every shared successor has one
    /// complete chain, independent of the order of snapshots in the graph.
    pub successor_chains: Vec<Vec<crate::SemanticPastIncarnationHandle>>,
    /// Root-only movement history: the selected physical card is separated
    /// from this incarnation by more than one zone change. This flag governs
    /// the final visit of a chain. Older visits are necessarily indirect.
    /// Every snapshot of an incarnation must agree.
    pub indirect_successors: std::collections::BTreeSet<SemanticSnapshotHandle>,
    /// Root-only historical cards with no current playable or outside-game
    /// successor (for example an editor removal). Definitions remain constrained
    /// by the snapshot; this never creates a live recipient identity.
    pub retired_successors: BTreeMap<SemanticSnapshotHandle, CardDefId>,
    /// Root-only links to sampled hidden cards. These guesses must never
    /// become live-object handles or identity links in a recipient export.
    pub hidden_successors: BTreeMap<SemanticSnapshotHandle, SemanticHiddenCardSlot>,
    pub rights: BTreeMap<PlayerId, SemanticHiddenRights>,
}

/// One hypothesized prior hidden-hand answer. Slots refer to the declared
/// hand vector and must satisfy the pinned production choice's domain/count.
/// Selected identities and counts never cross the recipient boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticConcealedGroupAnswer {
    pub player: PlayerId,
    pub hand_slots: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticConcealedDiscardPlacement {
    pub player: PlayerId,
    pub library_top_slots: Vec<u32>,
}

/// A position in a sampled hidden zone, not in an observed player view.
/// Hand indices follow the hypothesis vector, not a rules-significant order;
/// library indices count from the top. Other zone kinds are invalid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemanticHiddenCardSlot {
    pub owner: PlayerId,
    pub zone: ZoneKind,
    pub index: u32,
}

/// Hidden cards of one player that a recipient currently has a right to see,
/// apart from an in-flight decision's transient inspection. The recipient's
/// own hand is visible by policy and needs no right.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SemanticHiddenRights {
    /// Library cards with a granted position, counted from the top.
    pub library_positions: BTreeMap<u32, CardDefId>,
    /// Library cards known without a position.
    pub library_members: BTreeMap<CardDefId, u32>,
    /// Another player's hand cards the recipient sees.
    pub hand_members: BTreeMap<CardDefId, u32>,
}

/// Local identities for the root under construction: timestamps and events
/// by rank from reserved anchors, turns in chronological order, and live rows.
struct RootBinder<'a> {
    graph: &'a SemanticReferenceGraph,
    objects: BTreeMap<AnalysisHandle, ObjectId>,
    snapshots: BTreeMap<SemanticSnapshotHandle, LastKnownId>,
    abilities: BTreeMap<SemanticAbilityHandle, LastKnownId>,
    first: Timestamp,
    events: Vec<EventSeq>,
    turns: BTreeMap<SemanticTurn, TurnId>,
    /// Objects that left and stand again while one of them retires. A record
    /// of the one can name another that has no last known information yet.
    /// That reference stays live, as it was when both left (rules 608.2h and
    /// 704.3). It is empty at every other time.
    standing: BTreeMap<SemanticSnapshotHandle, ObjectId>,
}

impl<'a> RootBinder<'a> {
    fn new(
        graph: &'a SemanticReferenceGraph,
        first: Timestamp,
        events: Vec<EventSeq>,
    ) -> Result<Self, SimulationError> {
        Ok(Self {
            graph,
            objects: BTreeMap::new(),
            snapshots: BTreeMap::new(),
            abilities: BTreeMap::new(),
            first,
            events,
            turns: turn_identities(graph)?,
            standing: BTreeMap::new(),
        })
    }
}

/// The object of the root that a reference of the graph names.
fn resolved_reference(
    objects: &BTreeMap<AnalysisHandle, ObjectId>,
    snapshots: &BTreeMap<SemanticSnapshotHandle, LastKnownId>,
    value: SemanticObjectReference,
) -> Result<ObjectReference, SimulationError> {
    match value {
        SemanticObjectReference::Present(handle) => objects
            .get(&handle)
            .map(|object| ObjectReference::Live(*object))
            .ok_or(SimulationError::IncompleteKnowledge),
        SemanticObjectReference::Snapshot(handle) => snapshots
            .get(&handle)
            .map(|id| ObjectReference::LastKnown(*id))
            .ok_or(SimulationError::IncompleteKnowledge),
    }
}

impl SemanticEffectBinder for RootBinder<'_> {
    fn object(
        &mut self,
        value: &SemanticObjectReference,
    ) -> Result<ObjectReference, SimulationError> {
        if let SemanticObjectReference::Snapshot(handle) = value
            && !self.snapshots.contains_key(handle)
            && let Some(object) = self.standing.get(handle)
        {
            return Ok(ObjectReference::Live(*object));
        }
        resolved_reference(&self.objects, &self.snapshots, *value)
    }

    fn source(&mut self, value: &SemanticCostSource) -> Result<RulesSource, SimulationError> {
        Ok(match value {
            SemanticCostSource::Object(reference) => RulesSource::Object(self.object(reference)?),
            SemanticCostSource::Ability(handle) => RulesSource::Object(ObjectReference::LastKnown(
                *self
                    .abilities
                    .get(handle)
                    .ok_or(SimulationError::IncompleteKnowledge)?,
            )),
            SemanticCostSource::Rule(rule) => RulesSource::Rule(*rule),
            SemanticCostSource::Format(rule) => RulesSource::Format(*rule),
        })
    }

    fn timestamp(&mut self, value: SemanticTimestamp) -> Result<Timestamp, SimulationError> {
        let rank = self
            .graph
            .history
            .timestamps
            .iter()
            .position(|time| *time == value)
            .ok_or(SimulationError::InvalidObservation)?;
        let rank = u64::try_from(rank).map_err(|_| SimulationError::WorkBudget)?;
        Ok(Timestamp(self.first.0 + rank))
    }

    fn turn(&mut self, value: SemanticTurn) -> Result<TurnId, SimulationError> {
        self.turns
            .get(&value)
            .copied()
            .ok_or(SimulationError::InvalidObservation)
    }

    fn event(&mut self, value: SemanticEvent) -> Result<EventSeq, SimulationError> {
        self.graph
            .event_order
            .iter()
            .position(|event| *event == value)
            .map(|rank| self.events[rank])
            .ok_or(SimulationError::InvalidObservation)
    }
}

impl TurnMapper<SemanticTurn, SemanticTimestamp, SemanticObjectReference> for RootBinder<'_> {
    type Turn = TurnId;
    type Timestamp = Timestamp;
    type Reference = ObjectReference;
    type Error = SimulationError;
    fn turn(&mut self, value: &SemanticTurn) -> Result<TurnId, SimulationError> {
        SemanticEffectBinder::turn(self, *value)
    }
    fn timestamp(&mut self, value: &SemanticTimestamp) -> Result<Timestamp, SimulationError> {
        SemanticEffectBinder::timestamp(self, *value)
    }
    fn reference(
        &mut self,
        value: &SemanticObjectReference,
    ) -> Result<ObjectReference, SimulationError> {
        SemanticEffectBinder::object(self, value)
    }
}

/// Binds a retained combat to the root's objects, references and events. The
/// combat takes a fresh identity; bands keep their graph numbering.
struct CombatBinder<'a, 'b> {
    combat: CombatId,
    binder: &'a mut RootBinder<'b>,
}

impl
    CombatMapper<
        SemanticCombatHandle,
        AnalysisHandle,
        SemanticObjectReference,
        SemanticEvent,
        SemanticBandHandle,
    > for CombatBinder<'_, '_>
{
    type Combat = CombatId;
    type Object = ObjectId;
    type Reference = ObjectReference;
    type Event = EventSeq;
    type Band = BandId;
    type Error = SimulationError;
    fn combat(&mut self, _: &SemanticCombatHandle) -> Result<CombatId, SimulationError> {
        Ok(self.combat)
    }
    fn object(&mut self, value: &AnalysisHandle) -> Result<ObjectId, SimulationError> {
        self.binder
            .objects
            .get(value)
            .copied()
            .ok_or(SimulationError::IncompleteKnowledge)
    }
    fn reference(
        &mut self,
        value: &SemanticObjectReference,
    ) -> Result<ObjectReference, SimulationError> {
        SemanticEffectBinder::object(self.binder, value)
    }
    fn event(&mut self, value: &SemanticEvent) -> Result<EventSeq, SimulationError> {
        SemanticEffectBinder::event(self.binder, *value)
    }
    fn band(&mut self, value: &SemanticBandHandle) -> Result<BandId, SimulationError> {
        Ok(BandId(value.0))
    }
}

impl MagicEngine {
    /// Builds a root holding the graph's public state and the hypothesis's
    /// hidden zones, for independent search. Each player's deck is the
    /// hypothesis library at the bottom, then the cards the graph shows,
    /// then the hand, so every public row has a known witness card.
    ///
    /// # Errors
    /// Rejects another pack, unsupported families, invalid public topology,
    /// a hypothesis for other players, identities the pack lacks and
    /// state the production reducer refuses.
    pub fn from_semantic_graph(
        match_id: MatchId,
        seed: [u8; 32],
        pack: CardPack,
        graph: &SemanticReferenceGraph,
        hypothesis: &SemanticRootHypothesis,
    ) -> Result<Self, SimulationError> {
        Self::from_semantic_graph_with_bindings(match_id, seed, pack, graph, hypothesis)
            .map(|(engine, _)| engine)
    }

    /// Retains the graph's live-object labels for a search root. The labels
    /// are recipient handles, not identities from the authoritative engine.
    pub(crate) fn from_semantic_graph_with_bindings(
        match_id: MatchId,
        seed: [u8; 32],
        pack: CardPack,
        graph: &SemanticReferenceGraph,
        hypothesis: &SemanticRootHypothesis,
    ) -> Result<(Self, BTreeMap<AnalysisHandle, ObjectId>), SimulationError> {
        Self::build_semantic_root(
            match_id,
            seed,
            pack,
            graph,
            hypothesis,
            cost_root::RootCompletion::Complete,
        )
    }

    fn build_semantic_root(
        match_id: MatchId,
        seed: [u8; 32],
        pack: CardPack,
        graph: &SemanticReferenceGraph,
        hypothesis: &SemanticRootHypothesis,
        completion: cost_root::RootCompletion<'_>,
    ) -> Result<(Self, BTreeMap<AnalysisHandle, ObjectId>), SimulationError> {
        use SimulationError as Error;
        let _span = crate::state::profile::span("semantic_root");
        if graph.cardpack_hash != pack.canonical_hash() {
            return Err(Error::InvalidObservation);
        }
        if graph.commander_history_incomplete
            && matches!(completion, cost_root::RootCompletion::Complete)
        {
            return Err(Error::IncompleteKnowledge);
        }
        graph.validate_ordered_triggers(&pack)?;
        graph.validate_pending_continuation()?;
        graph.validate_topology()?;
        graph.validate_library_cast_sources()?;
        if !crate::game::play_permission::records_view::valid(graph, &pack, None) {
            return Err(Error::InvalidObservation);
        }
        let roster = players::validate_roster(graph, hypothesis)?;
        let ids = roster.as_slice();
        graph.validate_named_conjure(&pack)?;
        let hidden_conjure = HiddenConjuredCards::assign(graph, hypothesis)?;
        let outside_game = outside_game(graph, hypothesis, ids, completion)?;
        // Public rows in placement order: the battlefield, then each zone.
        // Tokens have no physical card; they are created at their place.
        let is_token = |row: &SemanticObjectState<AnalysisHandle>| row.representation.is_token();
        let battlefield = graph
            .battlefield
            .iter()
            .map(|row| captures::initial_row(row, graph))
            .collect::<Vec<_>>();
        // A token in another zone stands there until state-based actions are
        // checked (rule 704.5d). Each index is the place in its own zone.
        let tokens = battlefield
            .iter()
            .map(std::ops::Deref::deref)
            .enumerate()
            .chain(
                graph
                    .zones
                    .iter()
                    .flat_map(|zone| zone.cards.iter().enumerate()),
            )
            .filter(|(_, row)| is_token(row))
            .collect::<Vec<_>>();
        let rows = battlefield
            .iter()
            .map(std::ops::Deref::deref)
            .chain(graph.zones.iter().flat_map(|zone| &zone.cards))
            .filter(|row| !is_token(row))
            .collect::<Vec<&SemanticObjectState<AnalysisHandle>>>();
        let successors = match completion {
            cost_root::RootCompletion::Complete => retained::successors(graph, &rows, hypothesis)?,
            cost_root::RootCompletion::Cost(_) => Vec::new(),
        };
        let spells = graph
            .stack
            .iter()
            .filter_map(|entry| entry.spell.as_ref())
            .collect::<Vec<_>>();
        opaque::validate(&pack, completion, hypothesis, &rows, &spells, &successors)?;
        if !relations_recorded(
            graph,
            rows.iter()
                .chain(&spells)
                .chain(tokens.iter().map(|(_, row)| row)),
        ) {
            return Err(Error::IncompleteKnowledge);
        }
        let material_rows = rows
            .iter()
            .copied()
            .filter(|row| !opaque::cost_row(completion, row) && !derived::is_virtual(row))
            .collect::<Vec<_>>();
        let material_spells = spells
            .iter()
            .copied()
            .filter(|row| !opaque::cost_row(completion, row) && !derived::is_virtual(row))
            .collect::<Vec<_>>();
        let mut decks = opening::decks(
            &pack,
            ids,
            &material_rows,
            &material_spells,
            hypothesis,
            &hidden_conjure,
        )?;
        completion.append_retained_witnesses(graph, &mut decks)?;
        let scenario_origins = scenario_origins(
            &pack,
            graph,
            ids,
            &material_rows,
            &material_spells,
            hypothesis,
            &hidden_conjure,
        )?;
        let opening = graph
            .players
            .iter()
            .map(|player| (player.id, player.opening_hand))
            .collect::<Vec<_>>();
        let engine = Self::new_with_semantic_opening_and_outside_game(
            match_id,
            seed,
            pack,
            &super::topology::descriptor(graph),
            decks,
            outside_game,
            &opening,
        )
        .map_err(|_| Error::InvalidObservation)?;
        let (mut engine, emblems) = install_opening_emblems(engine, graph)?;
        install_scenario_origins(&mut engine, &scenario_origins)?;
        let successors = completion.bind_retained_witnesses(&engine, graph, successors)?;
        let opening::OpeningWitnesses {
            public: mut witnesses,
            hands,
        } = opening::witnesses(
            &engine,
            ids,
            &material_rows,
            &material_spells,
            hypothesis,
            &hidden_conjure,
        )?;
        let mut setup = SemanticSetup::new(engine).map_err(setup_error)?;
        players::install_day_night(&mut setup, graph)?;
        let anchor = setup
            .reserve_timestamps(graph.history.timestamps.len())
            .map_err(setup_error)?;
        let events = setup
            .reserve_events(graph.event_order.len())
            .map_err(setup_error)?;
        let locations = graph.locations.bind_existing(setup.engine())?;
        let mut binder = RootBinder::new(graph, anchor, events)?;
        bind_opening_emblems(&mut setup, &emblems, &mut binder)?;
        let engine = setup.engine();
        // Establish the current scalar turn before staging objects. Grant
        // sources may name live cards or retained occurrences not yet bound.
        // The complete schedule installs after those references exist.
        let mut turn = graph.turn.clone();
        if let Some(schedule) = turn.schedule.as_deref_mut() {
            schedule.clear_referring();
            turn.normalize_schedule();
        }
        let turn = turn
            .try_map_references(&mut binder)
            .map_err(|error| match error {
                crate::state::TurnMapError::Binding(error) => error,
                crate::state::TurnMapError::CollapsedSkippedParts => Error::InvalidObservation,
            })?;
        // A departed active turn and its participation must become visible
        // atomically; either alone is not a valid production state.
        let mut timing = players::participation_events(engine, graph, &mut binder)?;
        timing.push(MagicEventKind::TurnChanged {
            game: engine.state.active_game_id(),
            flow: engine.active_flow_id(),
            before: engine.active_flow().turn.clone(),
            after: turn,
        });
        setup.stage(timing).map_err(setup_error)?;
        for row in &rows {
            derived::place(
                &mut setup,
                row,
                &mut witnesses,
                &locations,
                &mut binder,
                completion,
            )?;
        }
        deal_hands(&mut setup, &hands)?;
        hidden_conjure.install(&mut setup, hypothesis)?;
        hand::bind(setup.engine(), graph, &mut binder.objects)?;
        install_rights(&mut setup, graph.viewer, hypothesis, completion)?;
        // Retained choices and stack announcements can reference
        // recipient-visible cards still in hidden zones.
        bind_visible_private_rows(
            setup.engine(),
            graph,
            hypothesis,
            completion,
            &mut binder.objects,
        )?;
        completion.bind_inspection(setup.engine(), graph, hypothesis, &mut binder.objects)?;
        library_cast_sources::bind(
            setup.engine(),
            graph,
            hypothesis,
            completion,
            &mut binder.objects,
        )?;
        let staged_spells = histories::install(
            &mut setup,
            graph,
            histories::CardHistories {
                visits: successors,
                indirect: &hypothesis.indirect_successors,
                tokens: &tokens,
            },
            &mut witnesses,
            &locations,
            &mut binder,
            completion,
        )?;
        captures::restore_current(&mut setup, graph, &locations, &mut binder)?;
        foretell::install_knowledge(&mut setup)?;
        foretell::install_deck_knowledge(&mut setup, graph, &binder.objects)?;
        // Snapshot reconstruction temporarily moves current cards away and
        // back. Those are construction witnesses, not information-losing
        // game actions: restore rights on their final incarnations.
        install_rights(&mut setup, graph.viewer, hypothesis, completion)?;
        install_relations(&mut setup, graph, &mut binder)?;
        for row in &graph.ability_snapshots {
            retained::retain_ability(&mut setup, row, &mut binder)?;
        }
        install_stack_and_effects(
            &mut setup,
            graph,
            &mut witnesses,
            &locations,
            &mut binder,
            completion,
            &staged_spells,
        )?;
        validate_spell_divisions(setup.engine(), graph, &binder)?;
        players::install_turn_schedule(&mut setup, graph, &mut binder)?;
        let drawn = draws::bindings(setup.engine(), graph, hypothesis)?;
        if let Some(history) = super::reconstruct_rules_history(
            setup.engine(),
            &graph.rules_history,
            &drawn,
            &mut binder,
        )? {
            setup.stage(vec![history]).map_err(setup_error)?;
        }
        resolving::install(&mut setup, graph, &mut binder)?;
        install_players_and_timing(&mut setup, graph, &mut binder)?;
        trigger_order::install(&mut setup, graph, &mut binder)?;
        pending::install_random_hand_reveal(&mut setup, graph, &binder.objects)?;
        pending::install_revealed_discard_hand(&mut setup, graph, &binder.objects)?;
        finish_recipient_root(setup, graph, binder, completion, ids, hypothesis)
    }
}

/// Validate announcement-time division facts without rechecking target legality:
/// a target may have become illegal since the spell was cast.
fn validate_spell_divisions(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    binder: &RootBinder<'_>,
) -> Result<(), SimulationError> {
    for entry in &graph.stack {
        if entry.spell.is_none() {
            continue;
        }
        let object = *binder
            .objects
            .get(&entry.object)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        let query = engine.rules_query();
        let row = query
            .object(object)
            .ok_or(SimulationError::InvalidObservation)?;
        let crate::state::ObjectRole::Spell(spell) = &row.role else {
            return Err(SimulationError::InvalidObservation);
        };
        if spell.cast_via
            == crate::state::CastMethod::Alternative(
                crate::game::graveyard_discard::GRAVEYARD_DISCARD_CAST,
            )
            && (entry
                .spell
                .as_ref()
                .is_none_or(|card| card.references.ordered != entry.references.ordered)
                || !crate::game::graveyard_cast_discard_recipient::public_selection(
                    engine,
                    row,
                    &spell.choices,
                ))
        {
            return Err(SimulationError::InvalidObservation);
        }
        // The root takes the announcement from the card row. The stack row
        // must state the same one.
        if entry
            .spell
            .as_ref()
            .is_some_and(|card| card.references.choices != entry.references.choices)
        {
            return Err(SimulationError::InvalidObservation);
        }
        engine
            .validate_retained_announcement(object, spell)
            .map_err(|_| SimulationError::InvalidObservation)?;
    }
    Ok(())
}

/// Bind each emblem handle to its object, and give the object the layer time
/// of the emblem that it rebuilds (rule 613.7).
fn bind_opening_emblems(
    setup: &mut SemanticSetup,
    emblems: &[crate::SemanticOpeningEmblem],
    binder: &mut RootBinder<'_>,
) -> Result<(), SimulationError> {
    if emblems.is_empty() {
        return Ok(());
    }
    let engine = setup.engine();
    let command = engine.location(crate::state::ZoneKind::Command, None);
    let objects = engine
        .objects_in(command)
        .iter()
        .copied()
        .filter(|object| {
            engine
                .rules_query()
                .object(*object)
                .is_some_and(|state| matches!(&state.role, crate::state::ObjectRole::Emblem { .. }))
        })
        .collect::<Vec<_>>();
    for (emblem, object) in emblems.iter().zip(objects) {
        if emblem.handle.0 == 0 || binder.objects.insert(emblem.handle, object).is_some() {
            return Err(SimulationError::InvalidObservation);
        }
        let time = SemanticEffectBinder::timestamp(binder, emblem.created_at)?;
        setup
            .rebind_emblem_timestamp(object, time)
            .map_err(setup_error)?;
    }
    Ok(())
}

/// The players whose part of the command zone is a deck.
fn deck_owners(graph: &SemanticReferenceGraph) -> Vec<PlayerId> {
    graph
        .locations
        .regions
        .iter()
        .filter(|region| region.configuration.kind == ZoneKind::Command)
        .filter_map(|region| match region.configuration.scope {
            crate::state::RegionScope::Player(player) => Some(player),
            crate::state::RegionScope::Shared
            | crate::state::RegionScope::Team(_)
            | crate::state::RegionScope::Flow(()) => None,
        })
        .collect()
}

fn install_opening_emblems(
    engine: MagicEngine,
    graph: &SemanticReferenceGraph,
) -> Result<(MagicEngine, Vec<crate::SemanticOpeningEmblem>), SimulationError> {
    // The decks of the command zone come first: their cards are rows of it.
    let engine = engine
        .with_initial_variant_decks(&deck_owners(graph))
        .map_err(|_| SimulationError::InvalidObservation)?;
    let mut emblems = Vec::new();
    for zone in graph.zones.iter().filter(|zone| !zone.emblems.is_empty()) {
        if zone.location.container.is_some()
            || !graph.locations.regions.iter().any(|region| {
                region.handle == zone.location.region
                    && region.configuration.kind == ZoneKind::Command
                    && matches!(
                        region.configuration.scope,
                        crate::state::RegionScope::Shared
                    )
            })
        {
            return Err(SimulationError::InvalidObservation);
        }
        emblems.extend_from_slice(&zone.emblems);
    }
    if emblems.is_empty() {
        return Ok((engine, emblems));
    }
    let engine = engine
        .with_initial_emblems(
            &emblems
                .iter()
                .map(|emblem| (emblem.owner, emblem.definition))
                .collect::<Vec<_>>(),
        )
        .map_err(|_| SimulationError::InvalidObservation)?;
    Ok((engine, emblems))
}

fn restore_pending_private_rows(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    snapshots: &BTreeMap<SemanticSnapshotHandle, LastKnownId>,
    players: &[PlayerId],
    hypothesis: &SemanticRootHypothesis,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    pending::restore(engine, graph, bindings, snapshots, players, hypothesis)?;
    graph.validate_reconstructed_control(engine)?;
    for card in &graph.visible_other_hands {
        let object = *bindings
            .get(&card.handle)
            .ok_or(Error::InvalidObservation)?;
        if engine.recipient_definition(graph.viewer, object) != Some(card.definition) {
            return Err(Error::InvalidObservation);
        }
    }
    let expected = graph
        .prior_revealed_draws
        .iter()
        .chain(graph.revealed_draw.iter())
        .map(|card| {
            bindings
                .get(&card.handle)
                .copied()
                .ok_or(Error::InvalidObservation)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let actual = crate::game::skip_replacement::pending_revealed_draws(engine).unwrap_or_default();
    if actual != expected {
        return Err(Error::InvalidObservation);
    }
    Ok(())
}

fn bind_visible_private_rows(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    hypothesis: &SemanticRootHypothesis,
    completion: cost_root::RootCompletion<'_>,
    bindings: &mut BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<(), SimulationError> {
    hand::bind_visible_others(engine, graph, bindings)?;
    bind_revealed_draws(engine, graph, hypothesis, completion, bindings)
}

fn finish_recipient_root(
    setup: SemanticSetup,
    graph: &SemanticReferenceGraph,
    binder: RootBinder<'_>,
    completion: cost_root::RootCompletion<'_>,
    ids: &[PlayerId],
    hypothesis: &SemanticRootHypothesis,
) -> Result<(MagicEngine, BTreeMap<AnalysisHandle, ObjectId>), SimulationError> {
    let mut binder = binder;
    let waiting_since = graph
        .caller_frames
        .iter()
        .map(|frame| {
            frame
                .since
                .map(|time| SemanticEffectBinder::timestamp(&mut binder, time))
                .transpose()
        })
        .collect::<Result<Vec<_>, _>>()?;
    let (mut bindings, snapshots) = (binder.objects, binder.snapshots);
    let mut setup = setup;
    if matches!(completion, cost_root::RootCompletion::Complete) {
        opaque::install_battlefield_knowledge(&mut setup, graph, &bindings)?;
    }
    // A payment can cast a face-down card in exile, so a cost root also
    // needs the right to look at it.
    opaque::install_exile_knowledge(&mut setup, graph, &bindings)?;
    let revealed = if let Some(choice) = &graph.pending_clash {
        if choice.cards.len() > 2 {
            return Err(SimulationError::InvalidObservation);
        }
        choice
            .cards
            .iter()
            .map(|card| card.handle)
            .collect::<Vec<_>>()
    } else if let Some(choice) = &graph.pending_public_library_piles {
        if choice.window.len() > usize::from(vizier_rules::library_pile_action::MAX_CARDS) {
            return Err(SimulationError::InvalidObservation);
        }
        choice.window.clone()
    } else {
        Vec::new()
    };
    if !revealed.is_empty() {
        let objects = revealed
            .iter()
            .map(|handle| {
                bindings
                    .get(handle)
                    .copied()
                    .ok_or(SimulationError::InvalidObservation)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let source = setup
            .engine()
            .active_flow()
            .stack
            .resolving
            .clone()
            .ok_or(SimulationError::InvalidObservation)?;
        let events = crate::game::knowledge::objects_mutations(
            setup.engine().rules_query(),
            &RulesSource::Object(source),
            ids,
            &objects,
        )
        .map_err(|_| SimulationError::InvalidObservation)?;
        setup.stage(events).map_err(setup_error)?;
    }
    revealed_cost::restore(&mut setup, ids)?;
    pending::stage_ordered_observation(&mut setup, graph, &bindings)?;
    let mut engine = completion.finish(setup, graph, &snapshots)?;
    pending::bind_retained_sources(&engine, graph, &snapshots, &mut bindings)?;
    let progress = if let Some(concealed) = &hypothesis.concealed_progress {
        Some(super::value_choice::import_concealed(
            concealed,
            |reference| match reference {
                crate::SemanticConcealedReference::Seen(reference) => {
                    resolved_reference(&bindings, &snapshots, reference)
                }
                crate::SemanticConcealedReference::Hidden(slot) => {
                    hidden_reference(&engine, hypothesis, completion, slot)
                }
            },
        )?)
    } else {
        graph
            .resolution_progress
            .as_ref()
            .map(|progress| {
                super::value_choice::import_progress(progress, |reference| {
                    resolved_reference(&bindings, &snapshots, reference)
                })
            })
            .transpose()?
    };
    engine.resolution_progress = progress.map(Box::new);
    restore_pending_private_rows(&mut engine, graph, &bindings, &snapshots, ids, hypothesis)?;
    let recorded = engine.resolution_progress.take().map(|record| *record);
    if recorded.is_some()
        && crate::game::analysis::semantic_references::resolution_progress(&engine) != recorded
    {
        return Err(SimulationError::InvalidObservation);
    }
    let frames = &graph.caller_frames;
    let waiting = super::caller_frames::import(&engine, frames, waiting_since, |named| {
        resolved_reference(&bindings, &snapshots, named)
    })?;
    if waiting.is_some() {
        let cursor = engine
            .in_flight
            .as_mut()
            .ok_or(SimulationError::InvalidObservation)?;
        cursor
            .evaluation
            .as_mut()
            .ok_or(SimulationError::InvalidObservation)?
            .caller = waiting;
        // The pause commits to the resolution that waits for it.
        cursor.refresh_hash();
    }
    validate_visible_library_positions(&engine, graph, hypothesis, completion, &bindings)?;
    library_cast_sources::validate(&engine, graph, completion, &bindings)?;
    // A stable priority window has already checked the live pairs. Recheck
    // against the reconstructed controllers, timestamps and creature types
    // after effects have been installed. A choice inside resolution can
    // precede the next state-based check.
    if matches!(
        engine.active_flow().priority,
        crate::state::PriorityState::Window { .. }
    ) && graph
        .relations
        .iter()
        .any(|relation| relation.kind == crate::state::RelationKind::Paired)
        && !crate::game::soulbond::invalid_relations(
            &engine.state,
            &engine.pack,
            &engine.characteristic_rules,
        )
        .map_err(|_| SimulationError::InvalidObservation)?
        .is_empty()
    {
        return Err(SimulationError::InvalidObservation);
    }
    super::super::semantic_prepared::validate(&engine)?;
    Ok((engine, bindings))
}

/// The card of the root's sampled hidden zone at a slot.
fn hidden_reference(
    engine: &MagicEngine,
    hypothesis: &SemanticRootHypothesis,
    completion: cost_root::RootCompletion<'_>,
    slot: SemanticHiddenCardSlot,
) -> Result<ObjectReference, SimulationError> {
    let object = match slot.zone {
        ZoneKind::Library => {
            completion.library_object(engine, hypothesis, slot.owner, slot.index)?
        }
        ZoneKind::Hand => {
            let index =
                usize::try_from(slot.index).map_err(|_| SimulationError::InvalidHypothesis)?;
            crate::game::analysis::semantic_hidden_hand::cards(engine, slot.owner)
                .nth(index)
                .ok_or(SimulationError::InvalidHypothesis)?
        }
        ZoneKind::Graveyard
        | ZoneKind::Battlefield
        | ZoneKind::Stack
        | ZoneKind::Exile
        | ZoneKind::Command
        | ZoneKind::Ante => {
            return Err(SimulationError::InvalidHypothesis);
        }
    };
    Ok(ObjectReference::Live(object))
}

fn bind_revealed_draws(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    hypothesis: &SemanticRootHypothesis,
    completion: cost_root::RootCompletion<'_>,
    bindings: &mut BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<(), SimulationError> {
    for card in graph
        .prior_revealed_draws
        .iter()
        .chain(graph.revealed_draw.iter())
        .chain(graph.visible_library.iter())
    {
        let object = completion.library_object(engine, hypothesis, card.owner, card.depth)?;
        if engine.card_definition(object) != Some(card.definition)
            || bindings.insert(card.handle, object).is_some()
        {
            return Err(SimulationError::InvalidObservation);
        }
    }
    Ok(())
}

/// Verify transient zone-policy visibility after the temporary witnesses have
/// left the library and the final library order is in place.
fn validate_visible_library_positions(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    hypothesis: &SemanticRootHypothesis,
    completion: cost_root::RootCompletion<'_>,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<(), SimulationError> {
    let query = engine.rules_query();
    let mut inspected =
        crate::game::resolution_evaluation::evaluated_library_inspection(engine, graph.viewer)
            .map(|(_, objects)| {
                objects
                    .into_iter()
                    .collect::<std::collections::BTreeSet<_>>()
            })
            .unwrap_or_default();
    inspected.extend(
        crate::game::draw_selection_replacement::inspected_library_objects(engine, graph.viewer)
            .map(|(_, objects)| objects)
            .unwrap_or_default(),
    );
    inspected.extend(crate::game::projection::offered_cards_inspection(
        engine,
        graph.viewer,
    ));
    for card in &graph.visible_library {
        let object = *bindings
            .get(&card.handle)
            .ok_or(SimulationError::InvalidObservation)?;
        let state = query
            .object(object)
            .ok_or(SimulationError::InvalidObservation)?;
        let region = query
            .active_game()
            .regions
            .get(state.location.region)
            .ok_or(SimulationError::InvalidObservation)?;
        let index = region
            .loose_objects
            .iter()
            .position(|candidate| *candidate == object)
            .ok_or(SimulationError::InvalidObservation)?;
        let physical_depth = region
            .loose_objects
            .len()
            .checked_sub(index + 1)
            .ok_or(SimulationError::InvalidObservation)?;
        let physical_depth =
            u32::try_from(physical_depth).map_err(|_| SimulationError::WorkBudget)?;
        let expected = completion.library_object(engine, hypothesis, card.owner, card.depth)?;
        if region.kind != ZoneKind::Library
            || region.scope != crate::state::RegionScope::Player(card.owner)
            || object != expected
            || (matches!(completion, cost_root::RootCompletion::Complete)
                && physical_depth != card.depth)
            || (!query
                .object_knowledge(graph.viewer, object)
                .contains(crate::state::KnowledgeMask::POSITION)
                && !crate::game::projection::library_position_visible_by_policy(
                    region,
                    graph.viewer,
                    index,
                ))
                && !inspected.contains(&object)
                && !crate::game::library_top_permission::visible_top(engine, graph.viewer, object)
        {
            return Err(SimulationError::InvalidObservation);
        }
    }
    Ok(())
}

/// The stack is installed bottom first. Spell rows consume their physical
/// witnesses; ability rows are reconstructed from recipient-permitted links.
fn install_stack_and_effects(
    setup: &mut SemanticSetup,
    graph: &SemanticReferenceGraph,
    witnesses: &mut BTreeMap<PlayerId, std::collections::VecDeque<ObjectId>>,
    locations: &crate::SemanticLocationBindings,
    binder: &mut RootBinder<'_>,
    completion: cost_root::RootCompletion<'_>,
    staged_spells: &std::collections::BTreeSet<AnalysisHandle>,
) -> Result<(), SimulationError> {
    resolving::restore_spell_choices(setup, graph, locations, binder, staged_spells)?;
    for entry in &graph.stack {
        if staged_spells.contains(&entry.object) {
            continue;
        }
        let object = if let Some(spell) = &entry.spell {
            derived::place(setup, spell, witnesses, locations, binder, completion)?
        } else if entry.references.inherent.is_some() {
            inherent::announce(setup, &entry.references, binder)?
        } else if entry.references.triggered.is_some() {
            announce_trigger(setup, &entry.references, binder)?
        } else {
            announce(setup, &entry.references, binder)?
        };
        if binder
            .objects
            .insert(entry.object, object)
            .is_some_and(|previous| previous != object)
        {
            return Err(SimulationError::InvalidObservation);
        }
    }
    resolving::restore_stack_order(setup, graph, binder)?;
    designations::install_current(setup, graph, binder)?;
    install_copy_states(setup, graph, binder)?;
    validate_rebound_registrations(setup.engine(), graph)?;
    let records = super::reconstruct_effects(setup.engine(), &graph.effects, binder)?;
    setup
        .stage(
            records
                .into_iter()
                .map(|effect| MagicEventKind::EffectCreated(Box::new(effect)))
                .collect(),
        )
        .map_err(setup_error)
}

/// A choice or copy effect can establish base characteristics without a
/// continuous effect. All live and retained-source bindings must exist before
/// restoring it, and active effects must see it before they are installed.
fn install_copy_states(
    setup: &mut SemanticSetup,
    graph: &SemanticReferenceGraph,
    binder: &mut RootBinder<'_>,
) -> Result<(), SimulationError> {
    for row in graph
        .battlefield
        .iter()
        .chain(graph.zones.iter().flat_map(|zone| &zone.cards))
        .chain(graph.stack.iter().filter_map(|entry| entry.spell.as_ref()))
    {
        let object = *binder
            .objects
            .get(&row.handle)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        captures::copy_state(setup, row, object, binder)?;
    }
    Ok(())
}

type Row<'a> = &'a SemanticObjectState<AnalysisHandle>;

/// Whether every relation these rows show derives from combat or has a
/// stored record in the graph.
fn relations_recorded<'a>(
    graph: &SemanticReferenceGraph,
    mut rows: impl Iterator<Item = &'a Row<'a>>,
) -> bool {
    rows.all(|row| {
        row.relations.iter().all(|relation| {
            matches!(
                relation.kind,
                crate::state::RelationKind::CombatOpponent
                    | crate::state::RelationKind::CombatBandmate
                    | crate::state::RelationKind::CombatAttacking
                    | crate::state::RelationKind::CombatBlocking
                    | crate::state::RelationKind::RingBearer
                    | crate::state::RelationKind::AttackingPlayer
                    | crate::state::RelationKind::Goaded
            ) || graph.relations.iter().any(|record| {
                record.kind == relation.kind
                    && record.from == relation.from
                    && record.to == relation.to
            })
        })
    })
}

/// Stages player state, then the priority window, with retained combat as
/// an initial fact when the graph has one.
fn install_players_and_timing(
    setup: &mut SemanticSetup,
    graph: &SemanticReferenceGraph,
    binder: &mut RootBinder<'_>,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    crate::game::analysis::semantic_commander::restore(setup, graph, &binder.objects)?;
    crate::game::analysis::semantic_attraction::restore(setup, graph, &binder.objects)?;
    dungeon::install(setup, graph, binder)?;
    let players = player_events(setup.engine(), graph, binder)?;
    setup.stage(players).map_err(setup_error)?;
    let engine = setup.engine();
    let before = engine.active_flow().priority.clone();
    if let Some(combat) = &graph.combat {
        // Retained combat installs with the window as an initial fact;
        // no declaration is replayed.
        let priority = graph.priority.local(engine.state.revision);
        let local = combat
            .try_map_references(&mut CombatBinder {
                combat: CombatId(engine.state.next_transaction.0),
                binder,
            })
            .map_err(|error| match error {
                crate::state::CombatMapError::Binding(error) => error,
                crate::state::CombatMapError::CollapsedBlockerHistory => Error::InvalidObservation,
            })?;
        let turn = engine.active_flow().turn.clone();
        setup
            .initialize_combat(turn, priority, local)
            .map_err(setup_error)?;
    } else {
        let after = graph
            .priority
            .local(vizier_core::StateRevision(engine.state.revision.0 + 1));
        if before != after {
            setup
                .stage(vec![MagicEventKind::PriorityChanged {
                    game: engine.state.active_game_id(),
                    flow: engine.active_flow_id(),
                    before,
                    after,
                }])
                .map_err(setup_error)?;
        }
    }
    Ok(())
}

/// Map each disclosed setup slot to a physical copy in the synthetic opening
/// library. Unbound slots may use only a card whose present identity is not
/// independently visible; otherwise re-export would add a missing handle.
fn scenario_origins(
    pack: &crate::CardPack,
    graph: &SemanticReferenceGraph,
    ids: &[PlayerId],
    rows: &[Row<'_>],
    spells: &[Row<'_>],
    hypothesis: &SemanticRootHypothesis,
    hidden_conjure: &HiddenConjuredCards,
) -> Result<Vec<(PlayerId, usize, u32)>, SimulationError> {
    use std::collections::BTreeSet;
    if graph.scenario_cards.len() > 16 {
        return Err(SimulationError::WorkBudget);
    }
    let mut slots = BTreeSet::new();
    let mut origins = Vec::new();
    for &player in ids {
        let mut candidates = hypothesis.libraries[&player]
            .iter()
            .enumerate()
            .rev()
            .filter(|(index, _)| !hidden_conjure.contains(player, ZoneKind::Library, *index))
            .map(|(_, definition)| (*definition, None, false))
            .collect::<Vec<_>>();
        for row in rows.iter().chain(spells).filter(|row| row.owner == player) {
            for definition in opening::definitions(pack, row, hypothesis)? {
                candidates.push((
                    definition,
                    Some(row.handle),
                    row.representation.card_definition().is_some(),
                ));
            }
        }
        let public = candidates.len();
        for (index, definition) in hypothesis.hands[&player].iter().copied().enumerate() {
            if hidden_conjure.contains(player, ZoneKind::Hand, index) {
                continue;
            }
            let handle = if player == graph.viewer {
                graph.recipient_hand.get(index).map(|card| card.handle)
            } else {
                graph
                    .visible_other_hands
                    .iter()
                    .filter(|card| card.owner == player)
                    .nth(index)
                    .map(|card| card.handle)
            };
            candidates.push((definition, handle, handle.is_some()));
        }
        let mut used = BTreeSet::new();
        for card in graph
            .scenario_cards
            .iter()
            .filter(|card| card.owner == player)
        {
            if !slots.insert(card.slot) {
                return Err(SimulationError::InvalidObservation);
            }
            let index = candidates
                .iter()
                .enumerate()
                .position(|(index, candidate)| {
                    !used.contains(&index)
                        && candidate.0 == card.definition
                        && match card.handle {
                            Some(handle) => candidate.1 == Some(handle),
                            None => !candidate.2,
                        }
                })
                .ok_or(SimulationError::InvalidObservation)?;
            if index >= public && player == graph.viewer && card.handle.is_none() {
                return Err(SimulationError::InvalidObservation);
            }
            used.insert(index);
            origins.push((player, index, card.slot));
        }
    }
    if graph
        .scenario_cards
        .iter()
        .any(|card| !ids.contains(&card.owner))
    {
        return Err(SimulationError::InvalidObservation);
    }
    Ok(origins)
}

fn install_scenario_origins(
    engine: &mut MagicEngine,
    origins: &[(PlayerId, usize, u32)],
) -> Result<(), SimulationError> {
    use crate::state::{CardSubstrate, ComponentArrangement, ComponentOrigin};
    if origins.is_empty() {
        return Ok(());
    }
    let mut scenario_slots = BTreeMap::new();
    for &(player, index, slot) in origins {
        if scenario_slots.insert((player, index), slot).is_some() {
            return Err(SimulationError::InvalidObservation);
        }
    }
    let mut library_components = Vec::new();
    for player in scenario_slots
        .keys()
        .map(|(player, _)| *player)
        .collect::<std::collections::BTreeSet<_>>()
    {
        let library = engine.objects_in(engine.location(ZoneKind::Library, Some(player)));
        for (index, object) in library.iter().enumerate() {
            let component = match &engine
                .state
                .objects()
                .get(*object)
                .ok_or(SimulationError::Construction)?
                .representation
            {
                crate::state::Representation::CardLike(card) => match &card.substrate {
                    CardSubstrate::Components {
                        arrangement: ComponentArrangement::Single { component },
                        ..
                    } => *component,
                    CardSubstrate::Components {
                        arrangement:
                            ComponentArrangement::Merged { .. }
                            | ComponentArrangement::Melded { .. }
                            | ComponentArrangement::Mutated { .. },
                        ..
                    }
                    | CardSubstrate::Opaque { .. }
                    | CardSubstrate::Token { .. }
                    | CardSubstrate::Virtual { .. } => return Err(SimulationError::Construction),
                },
                crate::state::Representation::Ability { .. }
                | crate::state::Representation::InherentAbility(_)
                | crate::state::Representation::Emblem { .. } => {
                    return Err(SimulationError::Construction);
                }
            };
            library_components.push((player, index, component));
        }
    }
    let mut deck_slots = BTreeMap::<PlayerId, u32>::new();
    let components = std::sync::Arc::make_mut(&mut engine.state.components);
    for (player, index, id) in library_components {
        let component = components
            .get_mut(id)
            .ok_or(SimulationError::Construction)?;
        if let Some(slot) = scenario_slots.remove(&(player, index)) {
            component.origin = ComponentOrigin::Scenario { slot };
        } else if let ComponentOrigin::Deck { seat, .. } = component.origin {
            let slot = deck_slots.entry(player).or_default();
            component.origin = ComponentOrigin::Deck { seat, slot: *slot };
            *slot = slot.checked_add(1).ok_or(SimulationError::WorkBudget)?;
        } else {
            return Err(SimulationError::Construction);
        }
    }
    if !scenario_slots.is_empty() {
        return Err(SimulationError::InvalidObservation);
    }
    // The synthetic opening deck included the setup copies. Compact the
    // remaining deck slots so inventory validation sees the original pool.
    engine.initial_state = crate::game::share_state(engine.state.clone());
    Ok(())
}

/// Names only remaining outside-game cards. The recipient's own definitions
/// are fixed by the graph; another player's inventory remains a hypothesis.
fn outside_game(
    graph: &SemanticReferenceGraph,
    hypothesis: &SemanticRootHypothesis,
    ids: &[PlayerId],
    completion: cost_root::RootCompletion<'_>,
) -> Result<Vec<(PlayerId, Vec<CardDefId>)>, SimulationError> {
    if hypothesis
        .outside_game
        .keys()
        .any(|player| !ids.contains(player))
    {
        return Err(SimulationError::InvalidObservation);
    }
    graph
        .players
        .iter()
        .map(|player| {
            let cards = if player.id == graph.viewer {
                if hypothesis
                    .outside_game
                    .get(&player.id)
                    .is_some_and(|proposed| {
                        let mut proposed = proposed.clone();
                        proposed.sort_unstable();
                        proposed != graph.recipient_outside_game
                    })
                {
                    return Err(SimulationError::InvalidObservation);
                }
                graph.recipient_outside_game.clone()
            } else {
                hypothesis
                    .outside_game
                    .get(&player.id)
                    .cloned()
                    .unwrap_or_default()
            };
            (u32::try_from(cards.len()) == Ok(player.outside_game)
                || (matches!(completion, cost_root::RootCompletion::Cost(_))
                    && player.id != graph.viewer
                    && cards.is_empty()))
            .then_some((player.id, cards))
            .ok_or(SimulationError::IncompleteKnowledge)
        })
        .collect()
}

/// Earlier turns keep their chronological order below the current turn,
/// whose identity is its ordinal.
fn turn_identities(
    graph: &SemanticReferenceGraph,
) -> Result<BTreeMap<SemanticTurn, TurnId>, SimulationError> {
    let turns =
        u64::try_from(graph.history.turns.len()).map_err(|_| SimulationError::WorkBudget)?;
    if turns > graph.turn.ordinal {
        return Err(SimulationError::InvalidObservation);
    }
    Ok(graph
        .history
        .turns
        .iter()
        .zip(1..)
        .map(|(turn, rank)| {
            let local = if *turn == graph.history.current_turn {
                graph.turn.ordinal
            } else {
                rank
            };
            (*turn, TurnId(local))
        })
        .collect())
}

fn deal_hands(
    setup: &mut SemanticSetup,
    hands: &[(PlayerId, ObjectId)],
) -> Result<(), SimulationError> {
    if hands.is_empty() {
        return Ok(());
    }
    let engine = setup.engine();
    let requests = hands
        .iter()
        .map(|(player, card)| {
            ZoneChangeRequest::move_to(
                *card,
                engine.state.active_game_id(),
                engine.location(ZoneKind::Hand, Some(*player)),
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            )
        })
        .collect::<Vec<_>>();
    let batch = engine
        .construction_batch(&requests)
        .map_err(|_| SimulationError::Construction)?;
    setup
        .stage(vec![MagicEventKind::ZoneChanged(batch)])
        .map_err(setup_error)
}

/// Installs the graph's stored relations once both endpoints exist, with
/// their source, creation time and duration.
fn install_relations(
    setup: &mut SemanticSetup,
    graph: &SemanticReferenceGraph,
    binder: &mut RootBinder<'_>,
) -> Result<(), SimulationError> {
    use crate::state::{RelationEndpoint, RelationState};
    if graph.relations.is_empty() {
        return Ok(());
    }
    let engine = setup.engine();
    let scope = (engine.state.active_game_id(), engine.active_flow_id());
    let ids = engine
        .state
        .relations()
        .next_ids_with_limit(graph.relations.len(), crate::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| SimulationError::WorkBudget)?;
    let mut events = Vec::with_capacity(ids.len());
    let mut paired = std::collections::BTreeSet::new();
    for (relation, id) in graph.relations.iter().zip(ids) {
        if relation.kind == crate::state::RelationKind::Paired {
            let (
                RelationEndpoint::Object(left @ SemanticObjectReference::Present(_)),
                RelationEndpoint::Object(right @ SemanticObjectReference::Present(_)),
            ) = (relation.from, relation.to)
            else {
                return Err(SimulationError::InvalidObservation);
            };
            // Each live object has at most one partner. The pair is created
            // by the first endpoint and lasts until the pairing ends.
            if relation.source != SemanticCostSource::Object(left)
                || relation.duration != crate::state::Duration::Permanent
                || !paired.insert(left)
                || !paired.insert(right)
            {
                return Err(SimulationError::InvalidObservation);
            }
        }
        let mut endpoints = [relation.from, relation.to].into_iter().map(|endpoint| {
            Ok(match endpoint {
                RelationEndpoint::Object(reference) => match binder.object(&reference)? {
                    ObjectReference::Live(object) => RelationEndpoint::Object(object),
                    ObjectReference::LastKnown(_) => {
                        return Err(SimulationError::IncompleteKnowledge);
                    }
                },
                RelationEndpoint::Player(player) => RelationEndpoint::Player(player),
                RelationEndpoint::Component(_)
                | RelationEndpoint::Team(_)
                | RelationEndpoint::Region(_)
                | RelationEndpoint::Effect(_) => return Err(SimulationError::IncompleteKnowledge),
            })
        });
        let (from, to) = (
            endpoints.next().ok_or(SimulationError::Construction)??,
            endpoints.next().ok_or(SimulationError::Construction)??,
        );
        drop(endpoints);
        events.push(MagicEventKind::RelationCreated(RelationState {
            id,
            game: scope.0,
            kind: relation.kind,
            from,
            to,
            source: binder.source(&relation.source)?,
            created_at: SemanticEffectBinder::timestamp(binder, relation.created_at)?,
            duration: super::effect_construction::local_duration(
                &relation.duration,
                binder,
                scope,
            )?,
        }));
    }
    setup.stage(events).map_err(setup_error)
}

/// Grants the recipient each hidden card the hypothesis gives it a right to
/// see: positioned library cards with their position, and the rest by
/// definition alone.
fn install_rights(
    setup: &mut SemanticSetup,
    viewer: PlayerId,
    hypothesis: &SemanticRootHypothesis,
    completion: cost_root::RootCompletion<'_>,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    let engine = setup.engine();
    let mut positioned = Vec::new();
    let mut known = Vec::new();
    for (player, rights) in &hypothesis.rights {
        let library = engine.objects_in(engine.location(ZoneKind::Library, Some(*player)));
        let hidden = hypothesis
            .libraries
            .get(player)
            .ok_or(Error::InvalidObservation)?
            .len();
        let library = library.get(..hidden).ok_or(Error::InvalidObservation)?;
        let mut used = std::collections::BTreeSet::new();
        for (position, card) in &rights.library_positions {
            let object = completion.library_object(engine, hypothesis, *player, *position)?;
            if engine.card_definition(object) != Some(*card) {
                return Err(Error::InvalidObservation);
            }
            used.insert(object);
            positioned.push(object);
        }
        let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(*player)));
        if *player == viewer && !rights.hand_members.is_empty() {
            return Err(Error::InvalidObservation);
        }
        for (objects, members) in [
            (library, &rights.library_members),
            (hand, &rights.hand_members),
        ] {
            for (card, count) in members {
                for _ in 0..*count {
                    let object = objects
                        .iter()
                        .copied()
                        .find(|object| {
                            engine.card_definition(*object) == Some(*card) && !used.contains(object)
                        })
                        .ok_or(Error::InvalidObservation)?;
                    used.insert(object);
                    known.push(object);
                }
            }
        }
    }
    let source = RulesSource::Rule(crate::state::RuleTag(104));
    let definition = crate::game::knowledge::ObjectKnowledgeSpec {
        facts: crate::state::KnowledgeMask(
            crate::state::KnowledgeMask::EXISTENCE.0
                | crate::state::KnowledgeMask::DEFINITION.0
                | crate::state::KnowledgeMask::FACE.0,
        ),
        duration: crate::state::Duration::Permanent,
    };
    // Grant identities come from the state, so each group stages first.
    for (objects, spec) in [
        (
            positioned,
            crate::game::knowledge::ObjectKnowledgeSpec::SELECTED_POSITION,
        ),
        (known, definition),
    ] {
        let objects = objects
            .into_iter()
            .filter(|object| {
                !setup
                    .engine()
                    .rules_query()
                    .object_knowledge(viewer, *object)
                    .contains(spec.facts)
            })
            .collect::<Vec<_>>();
        let events = crate::game::knowledge::objects_mutations_with(
            setup.engine().rules_query(),
            &source,
            &[viewer],
            &objects,
            &spec,
        )
        .map_err(|_| Error::Construction)?;
        setup.stage(events).map_err(setup_error)?;
    }
    Ok(())
}

/// Puts a triggered ability on the stack as production does: its trigger is
/// queued, which allocates a local trigger identity, then placed, which
/// leaves the queue and creates the stack object in one stage.
fn announce_trigger(
    setup: &mut SemanticSetup,
    references: &super::SemanticObjectReferences,
    binder: &mut RootBinder<'_>,
) -> Result<ObjectId, SimulationError> {
    use SimulationError as Error;
    let triggered = references
        .triggered
        .as_ref()
        .ok_or(Error::IncompleteKnowledge)?;
    let engine = setup.engine();
    let (game, flow) = (engine.state.active_game_id(), engine.active_flow_id());
    let trigger = engine.state.next_trigger;
    if triggered.is_copy {
        return trigger_copy::announce(setup, references, binder);
    }
    let source = binder.object(
        references
            .source
            .as_ref()
            .ok_or(Error::InvalidObservation)?,
    )?;
    let triggered = triggered.rebind_registered_timestamp(engine, binder)?;
    let pending = triggered.before_placement().reconstruct_pending(
        engine,
        crate::LocalPendingTrigger {
            source,
            trigger,
            caused_by: engine.state.next_event,
            placement: crate::state::TriggerPlacement::Waiting,
        },
        |reference| binder.object(reference),
    )?;
    let before = engine.active_flow().pending_triggers.clone();
    let mut queued = before.clone();
    queued.push_back(pending);
    setup
        .stage(vec![MagicEventKind::PendingTriggersChanged {
            game,
            flow,
            before,
            after: queued.clone(),
        }])
        .map_err(setup_error)?;
    let engine = setup.engine();
    let object = engine
        .state
        .objects()
        .next_ids_with_limit(1, crate::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| Error::WorkBudget)?[0];
    let ability =
        super::reconstruct_triggered_occurrence(engine, references, object, trigger, true, binder)?;
    let mut placed = queued.clone();
    placed.pop_back();
    setup
        .stage(vec![
            MagicEventKind::PendingTriggersChanged {
                game,
                flow,
                before: queued,
                after: placed,
            },
            MagicEventKind::ObjectCreated {
                object: Box::new(crate::game::stack_object::ability(
                    &engine.state,
                    object,
                    ability,
                )),
                placement: RegionPlacement::Top,
            },
        ])
        .map_err(setup_error)?;
    Ok(object)
}

/// Announces a stack ability from its references as a new stack object.
fn announce(
    setup: &mut SemanticSetup,
    references: &super::SemanticObjectReferences,
    binder: &mut RootBinder<'_>,
) -> Result<ObjectId, SimulationError> {
    let engine = setup.engine();
    let object = engine
        .state
        .objects()
        .next_ids_with_limit(1, crate::MAXIMUM_LIVE_ARENA_ENTRIES)
        .map_err(|_| SimulationError::WorkBudget)?[0];
    let row = super::SemanticAbilitySnapshot {
        handle: SemanticAbilityHandle(0),
        references: references.clone(),
    };
    let ability = super::reconstruct_ability_occurrence(engine, &row, object, binder)?;
    setup
        .stage(vec![MagicEventKind::ObjectCreated {
            object: Box::new(crate::game::stack_object::ability(
                &engine.state,
                object,
                ability,
            )),
            placement: RegionPlacement::Top,
        }])
        .map_err(setup_error)?;
    Ok(object)
}

/// The public occurrence that a rebound registration tracks must be the
/// actual marked exile successor (or its retained snapshot after it leaves).
/// Merely retargeting both source and capture to another card is not enough.
fn validate_rebound_registrations(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
) -> Result<(), SimulationError> {
    use crate::state::{EffectKind, TypedValue, ZoneKind};
    let is_exile = |location: &crate::SemanticLocation| {
        graph.locations.regions.iter().any(|region| {
            region.handle == location.region && region.configuration.kind == ZoneKind::Exile
        })
    };
    for effect in &graph.effects {
        let EffectKind::DelayedTrigger(trigger) = &effect.kind else {
            continue;
        };
        if !engine
            .pack
            .catalog()
            .ability(trigger.ability)
            .is_some_and(|ability| {
                crate::game::rebound::is_ability_for_catalog(engine.pack.catalog(), ability)
            })
        {
            continue;
        }
        let [TypedValue::Object(reference)] = effect.captured.as_slice() else {
            return Err(SimulationError::InvalidObservation);
        };
        let valid = match reference {
            SemanticObjectReference::Present(handle) => graph
                .zones
                .iter()
                .flat_map(|zone| &zone.cards)
                .find(|row| row.handle == *handle)
                .is_some_and(|row| {
                    is_exile(&row.location)
                        && effect.controller == Some(row.owner)
                        && row.representation.known().is_some_and(|card| {
                            card.face.cast_method == Some(crate::game::rebound::REBOUND_CAST)
                        })
                }),
            SemanticObjectReference::Snapshot(handle) => graph
                .snapshots
                .iter()
                .find(|row| row.handle == *handle)
                .is_some_and(|row| {
                    is_exile(&row.location)
                        && effect.controller == Some(row.owner)
                        && row.representation.known().is_some_and(|card| {
                            card.face.cast_method == Some(crate::game::rebound::REBOUND_CAST)
                        })
                }),
        };
        if !valid {
            return Err(SimulationError::InvalidObservation);
        }
    }
    Ok(())
}
