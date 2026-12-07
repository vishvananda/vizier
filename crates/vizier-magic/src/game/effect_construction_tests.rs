//! Graph roots rebuild exported effects with their exact retained card and
//! ability sources, and the construction owners reject what they cannot
//! place.
use std::collections::BTreeMap;

use super::effect_graph::{BEAR, GROWTH, activate, producer_engine};
use super::*;
use crate::game::semantic_setup::SemanticSetup;
use crate::state::{LastKnownId, RulesSource, Timestamp, TurnId};
use crate::{
    AnalysisHandle, SemanticAbilityHandle, SemanticCostSource, SemanticEffectBinder, SemanticEvent,
    SemanticObjectReference, SemanticReferenceGraph, SemanticSnapshotHandle, SemanticTimestamp,
    SemanticTurn, SimulationError, reconstruct_ability_occurrence, reconstruct_object_placement,
};
use vizier_core::EventSeq;

const TOTEM: &str = "00000000-0000-4000-8000-000000009964";
const RETAINED: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009951","name":"Graph Bear","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009952","name":"Graph Growth","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target creature gets +3/+3 until end of turn."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000009964","name":"Graph Totem","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"Sacrifice this artifact: Target creature gets +2/+2 until end of turn."}"#,
);
const RETAINED_LIBRARY: &[&str] = &[BEAR, GROWTH, TOTEM, BEAR];

/// A bear and an artifact on the battlefield with a pump spell in hand.
fn board() -> (MagicEngine, u64, ObjectId) {
    let pack = CardPack::from_json_lines(RETAINED).expect("retained pack");
    let deck = |cards: &[&str]| {
        cards
            .iter()
            .map(|oracle| pack.id_for_oracle(oracle).expect("card"))
            .collect::<Vec<_>>()
    };
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId(*b"effect-retain-01"),
        [23; 32],
        pack.clone(),
        [
            (PlayerId(1), deck(&[BEAR, BEAR, BEAR, BEAR, TOTEM, GROWTH])),
            (PlayerId(2), deck(&[BEAR; 6])),
        ],
        3,
    )
    .expect("engine");
    let mut command = 1;
    for oracle in [BEAR, TOTEM] {
        let object = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, oracle);
        submit(
            &mut engine,
            PlayerId(1),
            &mut command,
            MagicCommand::CastSpell { object },
        );
        pass(&mut engine, PlayerId(1), &mut command);
        pass(&mut engine, PlayerId(2), &mut command);
    }
    let bear = object_in(&engine, None, ZoneKind::Battlefield, BEAR);
    (engine, command, bear)
}

/// A bear pumped by a resolved spell and by the ability of an artifact
/// sacrificed to activate it, so both sources are retained information.
fn retained_engine() -> MagicEngine {
    let (mut engine, mut command, bear) = board();
    let growth = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, GROWTH);
    cast_target(
        &mut engine,
        PlayerId(1),
        &mut command,
        growth,
        Target::Object(bear),
    );
    pass(&mut engine, PlayerId(1), &mut command);
    pass(&mut engine, PlayerId(2), &mut command);
    activate(&mut engine, &mut command, TOTEM, bear);
    engine
}

/// The pump spell and the sacrificed artifact's pump ability both waiting on
/// the stack, the first player holding priority.
fn stacked_engine() -> MagicEngine {
    let (mut engine, mut command, bear) = board();
    let growth = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, GROWTH);
    cast_target(
        &mut engine,
        PlayerId(1),
        &mut command,
        growth,
        Target::Object(bear),
    );
    let totem = object_in(&engine, None, ZoneKind::Battlefield, TOTEM);
    let definition = engine.pack.id_for_oracle(TOTEM).expect("totem");
    let ability_ordinal = engine.pack.activated_ability_definitions(definition)[0].ordinal;
    let outcome = engine.submit(
        meta(&engine, PlayerId(1), command),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: totem,
                ability_ordinal,
            },
        },
    );
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("totem target: {outcome:?}");
    };
    committed(
        &engine.submit(
            meta(&engine, PlayerId(1), command),
            decision
                .choose_single(Target::Object(bear))
                .expect("legal target"),
        ),
    );
    engine
}

/// Test bindings: graph rows to placed objects, timestamps and events to
/// reserved anchors by rank, the current turn, and retained snapshots and
/// ability occurrences to the information production captured.
struct Binder<'a> {
    graph: &'a SemanticReferenceGraph,
    objects: BTreeMap<AnalysisHandle, ObjectId>,
    snapshots: BTreeMap<SemanticSnapshotHandle, LastKnownId>,
    abilities: BTreeMap<SemanticAbilityHandle, LastKnownId>,
    events: Vec<EventSeq>,
    turn: TurnId,
    first: Timestamp,
}

impl SemanticEffectBinder for Binder<'_> {
    fn object(
        &mut self,
        value: &SemanticObjectReference,
    ) -> Result<ObjectReference, SimulationError> {
        match value {
            SemanticObjectReference::Present(handle) => self
                .objects
                .get(handle)
                .map(|object| ObjectReference::Live(*object))
                .ok_or(SimulationError::IncompleteKnowledge),
            SemanticObjectReference::Snapshot(handle) => self
                .snapshots
                .get(handle)
                .map(|id| ObjectReference::LastKnown(*id))
                .ok_or(SimulationError::IncompleteKnowledge),
        }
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
        Ok(Timestamp(self.first.0 + rank as u64))
    }

    fn turn(&mut self, value: SemanticTurn) -> Result<TurnId, SimulationError> {
        (value == self.graph.history.current_turn)
            .then_some(self.turn)
            .ok_or(SimulationError::IncompleteKnowledge)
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

/// A fresh setup with timestamp and event anchors, bound topology and an
/// empty binder.
fn prepared<'a>(
    graph: &'a SemanticReferenceGraph,
    cards: &str,
    library: &[&str],
) -> (SemanticSetup, crate::SemanticLocationBindings, Binder<'a>) {
    let pack = CardPack::from_json_lines(cards).expect("pack");
    let deck = library
        .iter()
        .map(|oracle| pack.id_for_oracle(oracle).expect("card"))
        .collect::<Vec<_>>();
    let fresh = MagicEngine::new_with_opening_hands(
        MatchId(*b"effect-rebuild-1"),
        [37; 32],
        pack,
        [(PlayerId(1), deck.clone()), (PlayerId(2), deck)],
        0,
    )
    .expect("fresh root");
    let turn = fresh.active_flow().turn.turn;
    let mut setup = SemanticSetup::new(fresh).expect("setup");
    let first = setup
        .reserve_timestamps(graph.history.timestamps.len())
        .expect("timestamp anchors");
    // Independent event anchors in graph order. The same-priority change
    // spends or refunds nothing.
    let mut events = Vec::new();
    for _ in &graph.event_order {
        let engine = setup.engine();
        events.push(engine.state.next_event);
        let priority = engine.active_flow().priority.clone();
        setup
            .stage(vec![MagicEventKind::PriorityChanged {
                game: engine.state.active_game_id(),
                flow: engine.active_flow_id(),
                before: priority.clone(),
                after: priority,
            }])
            .expect("event anchor");
    }
    let locations = graph
        .locations
        .bind_existing(setup.engine())
        .expect("topology");
    let binder = Binder {
        graph,
        objects: BTreeMap::new(),
        snapshots: BTreeMap::new(),
        abilities: BTreeMap::new(),
        events,
        turn,
        first,
    };
    (setup, locations, binder)
}

#[test]
fn retained_construction_rejects_other_witnesses_and_unbound_sources() {
    let graph = retained_engine()
        .semantic_reference_graph(PlayerId(1))
        .expect("graph");
    let (setup, locations, mut binder) = prepared(&graph, RETAINED, RETAINED_LIBRARY);
    let engine = setup.engine();
    let spell = graph
        .snapshots
        .iter()
        .find(|row| row.references.choices.is_some())
        .expect("spell snapshot");
    let owned = |player, oracle| {
        let definition = engine.pack.id_for_oracle(oracle);
        engine
            .objects_in(engine.location(ZoneKind::Library, Some(player)))
            .iter()
            .copied()
            .find(|object| engine.card_definition(*object) == definition)
            .expect("library card")
    };
    let place = |row: &crate::SemanticSnapshotIdentity, witness, binder: &mut Binder<'_>| {
        reconstruct_object_placement(engine, row, witness, &locations, binder, None)
    };
    // Another card, or the same card of another owner, cannot stand in.
    for witness in [owned(PlayerId(1), BEAR), owned(PlayerId(2), GROWTH)] {
        assert_eq!(
            place(spell, witness, &mut binder),
            Err(SimulationError::InvalidObservation)
        );
    }
    // A card row that names a source would be an ability.
    let mut sourced = spell.clone();
    sourced.references.source = graph.ability_snapshots[0].references.source;
    assert_eq!(
        place(&sourced, owned(PlayerId(1), GROWTH), &mut binder),
        Err(SimulationError::InvalidObservation)
    );
    // The spell targets the unplaced bear.
    assert_eq!(
        place(spell, owned(PlayerId(1), GROWTH), &mut binder),
        Err(SimulationError::IncompleteKnowledge)
    );
    // The ability's source is the artifact's snapshot, which is not captured,
    // and an occurrence without an activated identity is not constructible.
    let ability = &graph.ability_snapshots[0];
    let object = engine
        .state
        .objects()
        .next_ids_with_limit(1, crate::MAXIMUM_LIVE_ARENA_ENTRIES)
        .expect("stack object")[0];
    assert_eq!(
        reconstruct_ability_occurrence(engine, ability, object, &mut binder),
        Err(SimulationError::IncompleteKnowledge)
    );
    let mut unidentified = ability.clone();
    unidentified.references.activated = None;
    assert_eq!(
        reconstruct_ability_occurrence(engine, &unidentified, object, &mut binder),
        Err(SimulationError::IncompleteKnowledge)
    );
}

#[test]
fn graph_roots_rebuild_effects_with_their_retained_sources() {
    // The producer board's ability sources, and a resolved instant and a
    // sacrificed artifact's ability as retained card sources, rebuild so the
    // root re-exports the same graph and expires the same effects.
    for viewer in [PlayerId(1), PlayerId(2)] {
        super::semantic_public::continues_like(producer_engine(), viewer);
        super::semantic_public::continues_like(retained_engine(), viewer);
    }
}

#[test]
fn graph_roots_rebuild_the_stack_and_resolve_it_like_the_source() {
    let engine = stacked_engine();
    let graph = engine.semantic_reference_graph(PlayerId(2)).expect("graph");
    // A spell with its card row and an activated ability whose source is the
    // sacrificed artifact's snapshot.
    assert_eq!(graph.stack.len(), 2);
    assert!(graph.stack[0].spell.is_some() && graph.stack[1].spell.is_none());
    for viewer in [PlayerId(1), PlayerId(2)] {
        super::semantic_public::continues_like(stacked_engine(), viewer);
    }
}

#[test]
fn graph_roots_reject_successors_of_another_card_or_owner() {
    let source = retained_engine();
    let graph = source.semantic_reference_graph(PlayerId(1)).expect("graph");
    let build = |hypothesis: &crate::SemanticRootHypothesis| {
        MagicEngine::from_semantic_graph(
            MatchId([5; 16]),
            [5; 32],
            source.pack.clone(),
            &graph,
            hypothesis,
        )
        .err()
    };
    let truth = super::semantic_public::truth(&source, &graph);
    let bear = graph.battlefield[0].handle;
    let mut wrong = truth.clone();
    for successor in wrong.successors.values_mut() {
        *successor = bear;
    }
    assert_eq!(build(&wrong), Some(SimulationError::InvalidObservation));
    let mut missing = truth.clone();
    missing.successors.clear();
    assert_eq!(build(&missing), Some(SimulationError::IncompleteKnowledge));
    let mut shared = truth;
    let first = *shared.successors.values().next().expect("successor");
    for successor in shared.successors.values_mut() {
        *successor = first;
    }
    assert_eq!(build(&shared), Some(SimulationError::InvalidObservation));
}
