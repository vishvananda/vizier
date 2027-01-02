//! Single-export graph construction and its private binding capture.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use super::{
    AnalysisHandle, Closure, Context, MagicEngine, MagicView, Namespaces, PaymentEvents,
    RecipientRowVisibility, SemanticAbilitySnapshot, SemanticHandCard, SemanticObjectReference,
    SemanticObjectState, SemanticReferenceGraph, SemanticScenarioCard, SemanticStackReferences,
    SemanticVisibleHandCard, SemanticZoneState, SimulationError, ViewerProjection, clash_choice,
    cleanup_discard_choice, coin_flip_choice, combat, component_choice, constrained_untap_choice,
    damage_order_choice, discard_placement_choice, draw_replacement_choice, effects,
    legend_rule_choice, mana_ability_choice, mode_choice, object_choice, object_group_choice,
    opening_bottom_choice, optional_untap_choice, outside_inventory, pending_contract,
    pending_entry_values, pending_payment, pending_targets, pending_variables, players, priority,
    proliferate_choice, revealed_draws, rules_history, stack_resolving, stored_relations,
    tap_state_choice, text_word_choice, trigger_order_choice, turn, turn_replacement_choice,
    value_choice, venture_choice, visible_library_cards, visible_other_hands,
    visible_recipient_hand, zones,
};
use crate::recipient::history::HistoryPosition;
use crate::state::{ObjectReference, ObjectRole, ObjectState, TargetRef};
use crate::{RecipientHistoryBindings, RecipientHistoryRebind};

/// Build the recipient graph from the presentation view's existing object
/// identities. The returned view is the same owned value used to build the
/// graph; no second projection is performed here. Persist any graph-only
/// handles in the caller's connection identity map on success.
pub(in crate::game) fn projected_graph(
    engine: &MagicEngine,
    projection: &mut ViewerProjection,
    view: MagicView,
    history: Option<(&RecipientHistoryBindings, HistoryPosition)>,
) -> Result<
    (
        MagicView,
        SemanticReferenceGraph,
        Option<RecipientHistoryRebind>,
    ),
    SimulationError,
> {
    let context = export_stage(
        Context::from_player_projection(engine, projection.clone(), view),
        "context",
    )?;
    let BoundExport {
        graph,
        history: bindings,
        ..
    } = export_bound(engine, &context, history)?;
    let (view, updated_projection) = export_stage(context.into_player_view(), "view bindings")?;
    *projection = updated_projection;
    Ok((view, graph, bindings))
}

pub(in crate::game::analysis) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<SemanticReferenceGraph, SimulationError> {
    export_bound(engine, context, None).map(|bound| bound.graph)
}

pub(super) struct BoundExport {
    pub(super) graph: SemanticReferenceGraph,
    pub(super) history: Option<RecipientHistoryRebind>,
    /// The record of the pause, when the graph cannot hold all of it.
    pub(super) concealed_progress: Option<super::SemanticConcealedProgress>,
    #[cfg(any(debug_assertions, feature = "performance-harness"))]
    pub(super) snapshots: BTreeMap<crate::state::LastKnownId, super::SemanticSnapshotHandle>,
}

/// Each object on the stack: its references first, then its spell facts.
fn export_stack(
    closure: &mut Closure<'_>,
    namespaces: &mut Namespaces,
) -> Result<Vec<SemanticStackReferences>, SimulationError> {
    let mut stack = Vec::new();
    for entry in &closure.context.view.stack {
        let object = closure.context.handle(entry.handle)?;
        let state = closure
            .engine
            .rules_query()
            .object(closure.context.object(object)?)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        let references = export_stage(closure.references(state, namespaces), "stack references")?;
        stack.push(SemanticStackReferences {
            object,
            references,
            spell: None,
        });
    }
    for entry in &mut stack {
        entry.spell = closure.stack_spell(entry.object, namespaces)?;
    }
    Ok(stack)
}

/// Each card that this recipient may see states its perpetual record.
fn attach_perpetual_records(
    closure: &mut Closure<'_>,
    history: &mut super::super::semantic_history::History,
    (recipient_hand, visible_other_hands): (
        &mut [SemanticHandCard],
        &mut [SemanticVisibleHandCard],
    ),
    (prior_revealed_draws, revealed_draw, visible_library): (
        &mut [super::SemanticRevealedDrawCard],
        &mut Option<super::SemanticRevealedDrawCard>,
        &mut [super::SemanticRevealedDrawCard],
    ),
    (pending_object_choice, pending_object_group): (
        &mut Option<super::SemanticPendingObjectChoice>,
        &mut Option<super::SemanticPendingObjectGroup>,
    ),
) -> Result<(), SimulationError> {
    super::perpetual_rows::attach(
        closure,
        history,
        recipient_hand
            .iter_mut()
            .map(|row| (row.handle, &mut row.perpetual))
            .chain(
                visible_other_hands
                    .iter_mut()
                    .map(|row| (row.handle, &mut row.perpetual)),
            )
            .chain(
                prior_revealed_draws
                    .iter_mut()
                    .chain(revealed_draw.iter_mut())
                    .chain(visible_library)
                    .map(|row| (row.handle, &mut row.perpetual)),
            )
            .chain(
                pending_object_choice
                    .iter_mut()
                    .flat_map(|choice| &mut choice.inspected)
                    .chain(
                        pending_object_group
                            .iter_mut()
                            .flat_map(|group| &mut group.inspected),
                    )
                    .map(|row| (row.handle, &mut row.perpetual)),
            ),
    )
}

pub(super) fn export_bound(
    engine: &MagicEngine,
    context: &Context,
    history_bindings: Option<(&RecipientHistoryBindings, HistoryPosition)>,
) -> Result<BoundExport, SimulationError> {
    // A resolution that waits for an event body is no part of the pause that
    // the other owners read. Export them without it, and it by itself.
    let waiting = engine
        .in_flight
        .as_ref()
        .and_then(|cursor| cursor.evaluation.as_ref())
        .and_then(|evaluation| evaluation.caller.as_deref());
    let Some(waiting) = waiting else {
        return export_pause(engine, context, history_bindings, None);
    };
    let mut bare = engine.clone();
    if let Some(cursor) = bare.in_flight.as_mut() {
        // The fence covers the waiting resolution. A fence that held holds
        // for the cursor without it.
        let fenced = cursor.fence_holds();
        if let Some(evaluation) = cursor.evaluation.as_mut() {
            evaluation.caller = None;
        }
        if fenced {
            cursor.refresh_hash();
        }
    }
    export_pause(&bare, context, history_bindings, Some(waiting))
}

fn export_pause(
    engine: &MagicEngine,
    context: &Context,
    history_bindings: Option<(&RecipientHistoryBindings, HistoryPosition)>,
    waiting: Option<&crate::state::CallerFrame>,
) -> Result<BoundExport, SimulationError> {
    if context.view.stack.len() > super::super::MAX_SIMULATION_STACK_ENTRIES {
        return Err(SimulationError::WorkBudget);
    }
    super::super::semantic_prepared::validate(engine)?;
    let topology = super::topology::export(engine)?;
    let mut closure = Closure {
        engine,
        context,
        past: BTreeMap::new(),
        pending: Vec::new(),
        abilities: BTreeMap::new(),
        pending_abilities: Vec::new(),
    };
    let mut namespaces = Namespaces {
        history: super::super::semantic_history::History::new(engine)?,
        events: PaymentEvents::new(engine.state.next_event),
        locations: super::super::semantic_locations::Locations::default(),
    };
    let stack = export_stack(&mut closure, &mut namespaces)?;
    let resolving = export_stage(stack_resolving::export(&mut closure), "resolving")?;
    let started = stack_resolving::start(engine, &mut namespaces.history)?;
    let battlefield = export_stage(closure.battlefield(&mut namespaces), "battlefield")?;
    let mut recipient_hand = visible_recipient_hand(context)?;
    let recipient_outside_game = outside_inventory::export(engine, context.view.viewer)?;
    let mut visible_other_hands = visible_other_hands(engine, context)?;
    let zones = export_stage(zones::export(&mut closure, &mut namespaces), "zones")?;
    let scenario_cards = scenario_cards(
        engine,
        context,
        &battlefield,
        &zones,
        &stack,
        &recipient_hand,
        &visible_other_hands,
    )?;
    let (turn, players, effects, relations, combat) =
        export_table_rows(&mut closure, &mut namespaces)?;
    let (pending_payment, pending_modes, pending_variables, pending_targets) =
        export_announcements(engine, context, &mut closure, &mut namespaces, &stack)?;
    let mut pending_object_choice = export_stage(
        object_choice::export(engine, context, &mut closure),
        "object choice",
    )?;
    let mut pending_object_group = object_group_choice::export(engine, context, &mut closure)?;
    let pending_text_word = text_word_choice::export(engine, context)?;
    let pending_tap_state = tap_state_choice::export(engine, context)?;
    let pending_mana_ability_choice = mana_ability_choice::export(engine, context)?;
    let pending_trigger_order =
        trigger_order_choice::export(&mut closure, &mut namespaces.history)?;
    let pending_optional_untap = optional_untap_choice::export(engine, context)?;
    let pending_constrained_untap = constrained_untap_choice::export(engine, context)?;
    let pending_turn_replacement = turn_replacement_choice::export(engine, context)?;
    let pending_opening_bottom = opening_bottom_choice::export(engine, context)?;
    let pending_coin_flip = coin_flip_choice::export(engine, context)?;
    let pending_component_choice = component_choice::export(engine, context)?;
    let pending_damage_order = damage_order_choice::export(engine, context)?;
    let pending_draw_replacement = draw_replacement_choice::export(engine, context)?;
    let pending_life_gain_replacement = super::life_gain_choice::export(engine, context)?;
    let pending_death_replacement = super::death_replacement_choice::export(engine, context)?;
    let pending_destruction_protection =
        super::destruction_protection_choice::export(engine, context)?;
    let (mut revealed_draw, mut prior_revealed_draws) = revealed_draws(engine, context)?;
    let bound_library = bound_library_handles(
        &zones,
        pending_object_choice.as_ref(),
        pending_object_group.as_ref(),
        prior_revealed_draws
            .iter()
            .chain(revealed_draw.iter())
            .map(|card| card.handle),
    );
    let mut visible_library = visible_library_cards(engine, context, &bound_library)?;
    let library_cast_sources = super::library_cast_sources::export(engine, context)?;
    let pending_cleanup_discard = cleanup_discard_choice::export(engine, context)?;
    let pending_legend_rule = legend_rule_choice::export(engine, context)?;
    let pending_discard_placement = discard_placement_choice::export(engine, context)?;
    let pending_voting = super::voting_choice::export(engine, context, &mut closure)?;
    let (resolution_progress, concealed_progress) =
        value_choice::export_progress(engine, &mut closure)?;
    let caller_frames =
        super::caller_frames::export(waiting, &mut closure, &mut namespaces.history)?;
    // The history follows every other owner, because a move binds a departed
    // object only if one of them names it.
    let rules_history = export_stage(
        rules_history::export(&mut closure, &mut namespaces.history),
        "history",
    )?;
    let (past, abilities) = export_stage(retained_rows(&mut closure, &mut namespaces), "retained")?;
    let turn_bindings = history_bindings.map(|_| namespaces.history.turn_bindings().clone());
    let (commanders, commander_history_incomplete) =
        super::super::semantic_commander::export(engine, context)?;
    let bounded_draw_progress = visible_bounded_draw_progress(
        engine,
        pending_variables.is_some()
            || pending_draw_replacement.is_some()
            || pending_component_choice.is_some(),
        pending_object_group.as_ref(),
    );
    attach_perpetual_records(
        &mut closure,
        &mut namespaces.history,
        (&mut recipient_hand, &mut visible_other_hands),
        (
            &mut prior_revealed_draws,
            &mut revealed_draw,
            &mut visible_library,
        ),
        (&mut pending_object_choice, &mut pending_object_group),
    )?;
    let mut graph = SemanticReferenceGraph {
        bidding: crate::game::resolution_evaluation::bidding::pending(engine)
            .cloned()
            .map(Box::new),
        bounded_draw_progress,
        attraction_lights: super::super::semantic_attraction::export(engine, context)?,
        commanders,
        commander_history_incomplete,
        topology,
        cardpack_hash: engine.pack.canonical_hash(),
        viewer: context.view.viewer,
        scenario_cards,
        library_cast_sources,
        draw_cast_source: super::super::semantic_draw_cast_source::export(engine, context)?,
        library_top_look: super::library_cast_sources::look_owners(engine, context.view.viewer),
        stack,
        resolving,
        resolving_since: started.since,
        resolving_draw_floor: started.draw_floor,
        resolving_illegal_slots: started.illegal_slots,
        battlefield,
        recipient_hand,
        named_conjured_cards: vec![],
        recipient_outside_game,
        visible_other_hands,
        combat,
        turn,
        day_night: engine.state.active_instance().day_night,
        priority: priority::export(engine),
        pending: engine.in_flight.is_some() || engine.boundary_work.is_some(),
        decision_control: pending_contract::export_control(engine)?,
        pending_modes,
        pending_venture: venture_choice::export(engine, context)?,
        pending_proliferate: proliferate_choice::export(engine, context)?,
        pending_entry_values: pending_entry_values(engine, context)?,
        pending_payment,
        pending_variables,
        pending_targets,
        effect_copy_entry: None,
        entry_selection: None,
        pending_object_choice,
        pending_clash: clash_choice::export(engine, context)?,
        pending_public_library_piles: super::public_library_piles::export(engine, context)?,
        pending_voting,
        voting_payoff: super::voting_payoff::export(engine, context)?,
        pending_object_group,
        pending_text_word,
        pending_tap_state,
        pending_mana_ability_choice,
        pending_trigger_order,
        pending_optional_untap,
        pending_constrained_untap,
        pending_turn_replacement,
        pending_opening_bottom,
        pending_coin_flip,
        pending_component_choice,
        pending_damage_order,
        pending_draw_replacement,
        pending_life_gain_replacement,
        pending_death_replacement,
        pending_destruction_protection,
        pending_batch_optional_payment_answers: super::batch_optional_payments::export(
            engine, context,
        )?,
        revealed_draw,
        prior_revealed_draws,
        visible_library,
        pending_cleanup_discard,
        pending_legend_rule,
        pending_value_choice: value_choice::export(engine, context)?,
        pending_discard_placement,
        resolution_progress: None,
        caller_frames,
        players,
        zones,
        relations,
        effects,
        rules_history,
        snapshots: past,
        ability_snapshots: abilities,
        event_order: namespaces.events.ordered(),
        history: namespaces.history.finish(),
        locations: namespaces.locations.finish(),
    };
    super::super::semantic_effect_copy_entry::complete_graph(engine, context, &mut graph)?;
    graph.validate_ordered_triggers(&engine.pack)?;
    value_choice::record_progress(&mut graph, resolution_progress);
    let bindings = bind_history(
        engine,
        &graph,
        history_bindings,
        turn_bindings.as_ref(),
        &closure.past,
    )?;
    Ok(BoundExport {
        graph,
        history: bindings,
        concealed_progress,
        #[cfg(any(debug_assertions, feature = "performance-harness"))]
        snapshots: closure.past,
    })
}

/// The turn, the players and the rows of effects, relations and combat.
type TableRows = (
    crate::SemanticTurnState,
    Vec<crate::SemanticPlayerState>,
    Vec<crate::SemanticEffectState>,
    Vec<crate::SemanticRelation>,
    Option<crate::SemanticCombatState>,
);

fn export_table_rows(
    closure: &mut Closure<'_>,
    namespaces: &mut Namespaces,
) -> Result<TableRows, SimulationError> {
    let turn = export_stage(turn::export(closure, &mut namespaces.history), "turn")?;
    let players = export_stage(
        players::export(closure, &mut namespaces.history, &mut namespaces.events),
        "players",
    )?;
    let effects = export_stage(
        effects::export(closure, &mut namespaces.history, &mut namespaces.events),
        "effects",
    )?;
    let relations = export_stage(
        stored_relations::export(closure, &mut namespaces.history),
        "relations",
    )?;
    let combat = export_stage(combat::export(closure, &mut namespaces.events), "combat")?;
    Ok((turn, players, effects, relations, combat))
}

/// The payment, modes, variables and targets of a pending announcement.
type Announcements = (
    Option<crate::SemanticPendingPayment>,
    Option<crate::SemanticPendingModes>,
    Option<crate::SemanticPendingVariables>,
    Option<crate::SemanticPendingTargets>,
);

fn export_announcements(
    engine: &MagicEngine,
    context: &Context,
    closure: &mut Closure<'_>,
    namespaces: &mut Namespaces,
    stack: &[SemanticStackReferences],
) -> Result<Announcements, SimulationError> {
    // Pending selections can introduce retained references. Export them before
    // draining the closure, not after snapshots have been finalized.
    let pending_payment = pending_payment::export(engine, context, closure)?;
    let pending_modes = mode_choice::export(engine, context, closure)?;
    let pending_variables = pending_variables(engine, context, closure)?;
    let mut pending_targets = pending_targets(engine, context, closure)?;
    if let Some(targets) = &mut pending_targets
        && let crate::SemanticPendingSubject::ResolutionAbility(handle) = targets.subject
        && targets.purpose == crate::SemanticTargetChoicePurpose::Targets
        && !engine.active_flow().pending_triggers.is_empty()
        && let Some(entry) = stack.iter().find(|entry| entry.object == handle)
        && let Some(first) = &entry.references.triggered
        && engine
            .pack
            .catalog()
            .ability(first.definition)
            .is_some_and(|ability| {
                super::pending_contract::admits_ordered_suffix(
                    ability,
                    first.controller,
                    targets.decision_player,
                    engine.decision_authority(targets.decision_player),
                    context.view.viewer,
                )
            })
    {
        let rows = trigger_order_choice::ordered(
            closure,
            &mut namespaces.history,
            targets.decision_player,
        )?;
        // Occurrences of another ability or source are not part of the graph.
        if rows.iter().all(|row| {
            super::pending_contract::same_occurrence(
                row,
                entry.references.source.as_ref(),
                first.definition,
            )
        }) {
            targets.ordered_triggers = rows;
        }
    }
    Ok((
        pending_payment,
        pending_modes,
        pending_variables,
        pending_targets,
    ))
}

fn bound_library_handles(
    zones: &[SemanticZoneState],
    object_choice: Option<&super::SemanticPendingObjectChoice>,
    object_group: Option<&super::SemanticPendingObjectGroup>,
    revealed_draws: impl Iterator<Item = AnalysisHandle>,
) -> BTreeSet<AnalysisHandle> {
    let mut handles = zones
        .iter()
        .flat_map(|zone| zone.cards.iter().map(|card| card.handle))
        .collect::<BTreeSet<_>>();
    if let Some(choice) = object_choice {
        handles.extend(choice.inspected.iter().map(|card| card.handle));
    }
    if let Some(choice) = object_group {
        handles.extend(choice.inspected.iter().map(|card| card.handle));
    }
    handles.extend(revealed_draws);
    handles
}

fn visible_bounded_draw_progress(
    engine: &MagicEngine,
    has_draw_prompt: bool,
    group: Option<&super::SemanticPendingObjectGroup>,
) -> Option<crate::state::BoundedDrawProgress> {
    let visible = has_draw_prompt
        || group.is_some_and(|choice| {
            matches!(
                choice.kind,
                crate::ObjectGroupChoiceKind::MiracleReveal
                    | crate::ObjectGroupChoiceKind::LibrarySelection
            )
        });
    if !visible {
        return None;
    }
    engine
        .in_flight
        .as_ref()
        .and_then(crate::game::resolution_evaluation::bounded_draws::progress)
        .cloned()
}

fn export_stage<T>(
    result: Result<T, SimulationError>,
    stage: &'static str,
) -> Result<T, SimulationError> {
    result.inspect_err(|error| {
        crate::fault_capture::note_subject(|| format!("recipient graph {stage}: {error:?}"));
    })
}

fn retained_rows(
    closure: &mut Closure<'_>,
    namespaces: &mut Namespaces,
) -> Result<
    (
        Vec<super::SemanticSnapshotIdentity>,
        Vec<SemanticAbilitySnapshot>,
    ),
    SimulationError,
> {
    let engine = closure.engine;
    let context = closure.context;
    let mut past = Vec::new();
    let mut abilities = Vec::new();
    let mut incarnations = super::super::semantic_incarnations::Incarnations::default();
    // Iterative closure handles shared/cyclic references without stack recursion.
    // Identity is allocated before visiting edges; only traversal order is public.
    let mut index = 0;
    while index < closure.pending.len() || abilities.len() < closure.pending_abilities.len() {
        if index == closure.pending.len() {
            let id = closure.pending_abilities[abilities.len()];
            let snapshot = engine
                .rules_query()
                .last_known(id)
                .ok_or(SimulationError::IncompleteKnowledge)?;
            abilities.push(SemanticAbilitySnapshot {
                handle: closure.abilities[&id],
                references: closure.references(
                    &without_ability_targets(engine, Cow::Borrowed(&snapshot.object)),
                    namespaces,
                )?,
            });
            continue;
        }
        let id = closure.pending[index];
        let snapshot = engine
            .rules_query()
            .last_known(id)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        let handle = closure.past[&id];
        let incarnation = incarnations.bind(engine, context, id)?;
        let object = without_spell_strikers(engine, &snapshot.object);
        let object = without_ability_targets(engine, object);
        past.push(closure.object_state(
            &object,
            &snapshot.characteristics,
            RecipientRowVisibility {
                owner: snapshot.effective_owner,
                definition_visible: false,
            },
            (
                handle,
                incarnation,
                SemanticObjectReference::Snapshot(handle),
            ),
            &snapshot.relations,
            namespaces,
        )?);
        index += 1;
    }
    Ok((past, abilities))
}

/// A spell with deathtouch that destroyed a permanent also targeted it, so a
/// root could rebuild neither record before the other. Deathtouch damage counts
/// only until the next check of state-based actions (rule 704.5h), and no rule
/// reads the sources of a departed permanent. Its record omits the spells.
fn without_spell_strikers<'a>(
    engine: &MagicEngine,
    object: &'a ObjectState,
) -> Cow<'a, ObjectState> {
    let query = engine.rules_query();
    let is_spell = |source: &ObjectReference| {
        let mut source = source.clone();
        query.resume_information_reference(&mut source).is_some()
            && query
                .reference_object(&source)
                .is_some_and(|source| matches!(source.role, ObjectRole::Spell(_)))
    };
    let ObjectRole::Permanent(permanent) = &object.role else {
        return Cow::Borrowed(object);
    };
    if !permanent.damage.deathtouch_sources.iter().any(&is_spell) {
        return Cow::Borrowed(object);
    }
    let mut object = object.clone();
    if let ObjectRole::Permanent(permanent) = &mut object.role {
        permanent
            .damage
            .deathtouch_sources
            .retain(|source| !is_spell(source));
    }
    Cow::Owned(object)
}

/// A spell or ability that countered an ability leaves a record when an effect
/// of it lasts. An ability that ceased to exist has no record as an object
/// (rule 113.7a), and no rule reads the targets of a departed spell or ability
/// that were abilities. The record omits them. Work is linear in the targets.
fn without_ability_targets<'a>(
    engine: &MagicEngine,
    object: Cow<'a, ObjectState>,
) -> Cow<'a, ObjectState> {
    let query = engine.rules_query();
    let is_ability = |target: &TargetRef| {
        matches!(target, TargetRef::Object(id)
            if query.object(*id).is_none()
                && query
                    .latest_last_known(*id)
                    .and_then(|known| query.last_known(known))
                    .is_some_and(|known| matches!(known.object.role, ObjectRole::StackAbility(_))))
    };
    let departed = match &object.role {
        ObjectRole::Spell(spell) => spell.choices.targets().any(is_ability),
        ObjectRole::StackAbility(ability) => ability.choices.targets().any(is_ability),
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => false,
    };
    if !departed {
        return object;
    }
    let mut object = object.into_owned();
    let choices = match &mut object.role {
        ObjectRole::Spell(spell) => Some(&mut spell.choices),
        ObjectRole::StackAbility(ability) => Some(&mut ability.choices),
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => None,
    };
    if let Some(choices) = choices {
        for group in &mut choices.target_groups {
            group.targets.retain(|target| !is_ability(target));
        }
    }
    Cow::Owned(object)
}

fn scenario_cards(
    engine: &MagicEngine,
    context: &Context,
    battlefield: &[SemanticObjectState<AnalysisHandle>],
    zones: &[SemanticZoneState],
    stack: &[SemanticStackReferences],
    hand: &[SemanticHandCard],
    other_hands: &[SemanticVisibleHandCard],
) -> Result<Vec<SemanticScenarioCard>, SimulationError> {
    use crate::state::{ComponentOrigin, ComponentOwner};
    let visible = battlefield
        .iter()
        .chain(zones.iter().flat_map(|zone| &zone.cards))
        .chain(stack.iter().filter_map(|entry| entry.spell.as_ref()))
        .filter(|row| row.representation.card_definition().is_some())
        .map(|row| row.handle)
        .chain(hand.iter().map(|card| card.handle))
        .chain(other_hands.iter().map(|card| card.handle))
        .collect::<BTreeSet<_>>();
    let initial = engine.initial_state();
    let mut cards = Vec::new();
    for (id, original) in initial.components.iter() {
        let ComponentOrigin::Scenario { slot } = original.origin else {
            continue;
        };
        let ComponentOwner::Player(owner) = original.owner else {
            return Err(SimulationError::IncompleteKnowledge);
        };
        let current = engine
            .state
            .components
            .get(id)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        let handle = current
            .current_object
            .and_then(|object| context.bound_object(object).ok())
            .filter(|handle| visible.contains(handle));
        cards.push(SemanticScenarioCard {
            slot,
            owner,
            definition: original.definition,
            handle,
        });
    }
    if cards.len() > 16 {
        return Err(SimulationError::WorkBudget);
    }
    cards.sort_by_key(|card| card.slot);
    Ok(cards)
}

fn bind_history(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    history_bindings: Option<(&RecipientHistoryBindings, HistoryPosition)>,
    turn_bindings: Option<&BTreeMap<crate::state::TurnId, crate::SemanticTurn>>,
    snapshots: &BTreeMap<crate::state::LastKnownId, super::SemanticSnapshotHandle>,
) -> Result<Option<RecipientHistoryRebind>, SimulationError> {
    history_bindings
        .zip(turn_bindings)
        .map(|((source, position), turns)| {
            RecipientHistoryRebind::from_export(engine, source, turns, snapshots, graph, position)
                .map_err(|error| match error {
                    crate::HistorySourceError::Bound => SimulationError::WorkBudget,
                    crate::HistorySourceError::Scope
                    | crate::HistorySourceError::Epoch
                    | crate::HistorySourceError::Position
                    | crate::HistorySourceError::Coverage
                    | crate::HistorySourceError::UnsupportedFlow
                    | crate::HistorySourceError::UnavailableEvidence
                    | crate::HistorySourceError::UnknownBinding
                    | crate::HistorySourceError::Engine => SimulationError::IncompleteKnowledge,
                })
        })
        .transpose()
}
