//! Belief search over worlds built from one recipient's reference graph. Each
//! world is a sampled hypothesis made into an independent root; the search
//! never consults the live engine the graph came from.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::collections::BTreeMap;

use super::{RecipientHypothesisSource, SemanticHiddenRights, SemanticReferenceGraph};
use crate::bot_search::{
    BeliefActionValue, BeliefSearchReport, DecisionPosition, MaterialEvaluator, ObjectivePosition,
    ProofLimits, ProofTable, ProofValue, SearchError, SearchLimits, SearchScore, SearchStats,
    TurnObjective, prove_with_table,
};
use crate::game::analysis::{
    HypotheticalPosition, SimulationAction, SimulationActionKind, SimulationActions,
    SimulationDecision,
};
use crate::recipient::knowledge_batch::RecipientKnowledge;
use crate::{
    CardPack, CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, SimulationError,
    SimulationTransition,
};
use vizier_core::{ActorId, CanonicalHasher, ClientCommandId, MatchId, PlayerId};

/// Worlds one search may compare, as belief search allows.
pub const MAX_SEMANTIC_SEARCH_WORLDS: usize = 32;
/// Rules work for replaying one prefix action in one world.
const PREFIX_WORK: u32 = 1_000_000;

/// What one recipient knows at its last stable decision, the public actions
/// taken since, and how many worlds to sample.
pub struct SemanticSearchRequest<'a> {
    pub graph: &'a SemanticReferenceGraph,
    pub object_coin_receipt: Option<&'a crate::AdmittedObjectCoinReceipt>,
    pub called_coin_receipt: Option<&'a crate::AdmittedCalledCoinReceipt>,
    pub library_mill_receipt: Option<crate::AdmittedLibraryMillReceipt>,
    pub milled_selection_receipt: Option<&'a crate::AdmittedMilledSelectionReceipt>,
    pub knowledge: &'a RecipientKnowledge,
    pub rights: &'a BTreeMap<PlayerId, SemanticHiddenRights>,
    pub hypothesis_source: &'a dyn RecipientHypothesisSource,
    /// Actions replayed in every world after its root is built, reaching a
    /// pending decision the graph cannot stand at. They name the recipient's
    /// handles, so they must be its own actions or name no object.
    pub prefix: &'a [SimulationAction],
    pub worlds: usize,
    pub seed: [u8; 32],
    /// A player who must win by the end of a turn, as a puzzle requires.
    pub objective: Option<TurnObjective>,
    /// Count ordinary play's horizon in decisions rather than rule steps, as
    /// [`crate::bot_search::DecisionPosition::with_decision_horizon`] does.
    pub decision_horizon: bool,
    /// A memo the recipient's searches share, so one reads back positions
    /// an earlier one worked out. Positions key their root's handles by the
    /// objects' labels, so a root built from a later view of the same game
    /// shares the positions an earlier root reached, as long as the view's
    /// handles and the sampled hidden cards agree.
    pub memo: Option<&'a crate::bot_search::SearchMemo>,
    /// Order each position's edges by the board as they leave it, as
    /// [`crate::bot_search::DecisionPosition::with_quick_order`] does.
    pub quick_order: bool,
}

/// Samples the requested worlds from the recipient's graph, knowledge and
/// rights, builds each into a root and compares the root actor's decisions
/// across them. Every root re-exports the recipient's graph, so the worlds
/// share its handles and a chosen decision names the same objects in the
/// recipient's own view. A decision is complete: an announcement with its
/// prompts answered and its payment planned, or a single action the rules
/// ask for. Nothing is omitted by policy and nothing cancels.
///
/// # Errors
/// Rejects a world count outside `1..=32`, a graph a root cannot stand at,
/// and sampling or search failures.
pub fn semantic_belief_search(
    pack: &CardPack,
    request: &SemanticSearchRequest<'_>,
    limits: SearchLimits,
) -> Result<BeliefSearchReport<SimulationDecision>, SearchError<SimulationError>> {
    let mut table = ProofTable::default();
    semantic_belief_search_with(pack, request, limits, &mut table)
}

/// As [`semantic_belief_search`], with a proof table kept from one decision
/// to the next: the rest of a line proven before the last decision is read
/// from it rather than searched again.
///
/// # Errors
/// As [`semantic_belief_search`].
pub fn semantic_belief_search_with(
    pack: &CardPack,
    request: &SemanticSearchRequest<'_>,
    limits: SearchLimits,
    table: &mut ProofTable,
) -> Result<BeliefSearchReport<SimulationDecision>, SearchError<SimulationError>> {
    semantic_belief_search_evaluated(
        pack,
        request,
        limits,
        table,
        &MaterialEvaluator::new(pack.clone()),
    )
}

/// As [`semantic_belief_search_with`], with the leaf evaluator supplied.
/// The search, the action set and every budget are identical whichever
/// evaluator is passed, so two evaluators compared through this entry point
/// differ only in how they price a quiet position.
///
/// # Errors
/// As [`semantic_belief_search`].
pub fn semantic_belief_search_evaluated<E>(
    pack: &CardPack,
    request: &SemanticSearchRequest<'_>,
    limits: SearchLimits,
    table: &mut ProofTable,
    evaluator: &E,
) -> Result<BeliefSearchReport<SimulationDecision>, SearchError<SimulationError>>
where
    E: crate::bot_search::SearchEvaluator<crate::SimulationEvaluationObservation>,
{
    if !(1..=MAX_SEMANTIC_SEARCH_WORLDS).contains(&request.worlds) {
        return Err(SearchError::InvalidWorldCount);
    }
    let started = limits.deadline.map(|deadline| (deadline.now_ms)());
    // The trace reads a clock only when asked: a WASM target has none.
    let trace = std::env::var_os("VIZIER_PROOF_TRACE").is_some();
    let built = trace.then(std::time::Instant::now);
    let positions = (0..request.worlds)
        .map(|index| world(pack, request, index))
        .collect::<Result<Vec<_>, SimulationError>>()
        .map_err(SearchError::Position)?;
    if let Some(built) = built {
        eprintln!(
            "worlds built in {:.0}ms",
            built.elapsed().as_secs_f64() * 1_000.0
        );
    }
    let mut proof_stats = SearchStats::default();
    if request.objective.is_some()
        && let Some(report) = proven_decision(
            &positions,
            request.graph.viewer,
            limits,
            &mut proof_stats,
            table,
        )?
    {
        return Ok(report);
    }
    if let Some(report) = forced_decision(&positions, limits)? {
        return Ok(report);
    }
    // Experiment: one world is an ordinary position, which the plain search
    // decides with its own table and the memo's facts.
    if positions.len() == 1 && std::env::var_os("VIZIER_SINGLE_WORLD_MINIMAX").is_some() {
        let report =
            crate::bot_search::minimax(&positions[0], evaluator, request.graph.viewer, limits)?;
        let static_action = match (&report.action, report.partial_action, report.no_progress) {
            (None, None, false) => {
                use crate::bot_search::SearchPosition;
                let actions = positions[0]
                    .legal_actions(limits.actions_per_node)
                    .map_err(SearchError::Position)?
                    .actions;
                crate::bot_search::static_belief_choice(
                    &positions,
                    evaluator,
                    request.graph.viewer,
                    limits.work_per_transition,
                    &actions,
                )
            }
            (_, partial, _) => partial,
        };
        return Ok(BeliefSearchReport {
            candidates: report
                .root_values
                .into_iter()
                .map(|(action, score)| BeliefActionValue {
                    action,
                    score_sum: i64::from(score.value()),
                    worst: score,
                    best: score,
                    proven: false,
                })
                .collect(),
            action: report.action,
            completed_depth: report.completed_depth,
            samples: 1,
            interrupted: report.interrupted,
            truncated_actions: report.truncated_actions,
            no_progress: report.no_progress,
            excluded_actions: Vec::new(),
            static_action,
            stats: report.stats,
        });
    }
    let mut report = if crate::bot_search::mcts_steps_selected() {
        crate::bot_search::belief_mcts_steps(
            &positions,
            evaluator,
            request.graph.viewer,
            limits,
            |position| position.decision_position().position().clone(),
        )?
    } else {
        let mut report =
            crate::bot_search::belief_minimax(&positions, evaluator, request.graph.viewer, limits)?;
        super::search_worlds::widen(pack, request, limits, evaluator, &mut report, started)?;
        report
    };
    if report.action.is_none() && !report.no_progress {
        use crate::bot_search::SearchPosition;
        // Every root action is a whole decision, so its result can be read.
        if let Some(world) = positions.first() {
            let actions = world
                .legal_actions(limits.actions_per_node)
                .map_err(SearchError::Position)?
                .actions;
            report.static_action = crate::bot_search::static_belief_choice(
                &positions,
                evaluator,
                request.graph.viewer,
                limits.work_per_transition,
                &actions,
            );
        }
    }
    report.stats.nodes += proof_stats.nodes;
    report.stats.transitions += proof_stats.transitions;
    report.stats.cache_hits += proof_stats.cache_hits;
    report.stats.rules_work += proof_stats.rules_work;
    Ok(report)
}

/// World `index` of `request`: a root dealt from its hypothesis source with
/// the world's own seed, the prefix replayed, set up for the belief search.
///
/// # Errors
/// Rejects a hypothesis the source cannot deal or a prefix that does not
/// replay.
pub(super) fn world(
    pack: &CardPack,
    request: &SemanticSearchRequest<'_>,
    index: usize,
) -> Result<ObjectivePosition, SimulationError> {
    let seed = world_seed(request.seed, index);
    let hypothesis = dealt(pack, request, seed)?;
    built(pack, request, (index, None), seed, &hypothesis)
}

/// The hidden cards one world's `seed` deals.
///
/// # Errors
/// Rejects a hypothesis the source cannot deal.
pub(super) fn dealt(
    pack: &CardPack,
    request: &SemanticSearchRequest<'_>,
    seed: [u8; 32],
) -> Result<super::SemanticRootHypothesis, SimulationError> {
    let _sampling = crate::state::profile::span("sample_root");
    let mut hypothesis = request.hypothesis_source.sample_root(
        pack,
        request.graph,
        request.knowledge,
        request.rights,
        seed,
    )?;
    hypothesis.object_coin_receipt = request.object_coin_receipt.cloned();
    hypothesis.called_coin_receipt = request.called_coin_receipt.cloned();
    hypothesis.library_mill_receipt = request.library_mill_receipt;
    hypothesis.milled_selection_receipt = request.milled_selection_receipt.cloned();
    Ok(hypothesis)
}

/// The world `hypothesis` deals, numbered `index`, built from `seed`, with
/// `inert`'s hand casting nothing when it names a player.
///
/// # Errors
/// Rejects a root the hypothesis does not build or a prefix that does not
/// replay.
pub(super) fn built(
    pack: &CardPack,
    request: &SemanticSearchRequest<'_>,
    (index, inert): (usize, Option<PlayerId>),
    seed: [u8; 32],
    hypothesis: &super::SemanticRootHypothesis,
) -> Result<ObjectivePosition, SimulationError> {
    let mut identity = [0; 16];
    identity.copy_from_slice(&seed[..16]);
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId(identity),
        seed,
        pack.clone(),
        request.graph,
        hypothesis,
    )?;
    let id = u64::try_from(index).map_err(|_| SimulationError::WorkBudget)?;
    let mut position = HypotheticalPosition::new(root, id, bindings);
    // Roots are staged through production like materialized ones;
    // payment source classes are certified for them as well.
    position.planning_certified = true;
    if let Some(player) = inert {
        position = position.with_inert_hand(player);
    }
    // A pending decision is reached by replaying the announcement so
    // far; the search then enumerates the ways to finish it.
    for action in request.prefix {
        let SimulationTransition::Complete { position: next, .. } =
            position.fork_after(action, PREFIX_WORK)?
        else {
            return Err(SimulationError::WorkBudget);
        };
        position = next;
    }
    let position = DecisionPosition::new(position);
    let position = if request.quick_order {
        position.with_quick_order()
    } else {
        position
    };
    let position = match request.memo {
        Some(memo) => position.sharing_memo(std::sync::Arc::clone(memo)),
        None => position,
    };
    let position = if request.objective.is_none() && !request.decision_horizon {
        position.with_step_horizon()
    } else {
        position
    };
    Ok(ObjectivePosition::new(position, request.objective))
}

/// The decision itself when the recipient has exactly one, found without a
/// search.
///
/// A search of one decision can only return it, and it still read that
/// decision's subtree to the full horizon: forced passes in a browser game
/// spent up to 1,259 nodes each choosing the only thing there was to do. The
/// root decisions are the recipient's own, read from what it may know, so
/// every world offers the same ones and the first world speaks for all.
fn forced_decision(
    worlds: &[ObjectivePosition],
    limits: SearchLimits,
) -> Result<Option<BeliefSearchReport<SimulationDecision>>, SearchError<SimulationError>> {
    use crate::bot_search::SearchPosition;
    let Some(world) = worlds.first() else {
        return Ok(None);
    };
    let actions = world
        .legal_actions(limits.actions_per_node)
        .map_err(SearchError::Position)?;
    let [decision] = actions.actions.as_slice() else {
        return Ok(None);
    };
    if !actions.complete {
        return Ok(None);
    }
    Ok(Some(BeliefSearchReport {
        action: Some(decision.clone()),
        candidates: Vec::new(),
        completed_depth: 0,
        samples: worlds.len(),
        interrupted: false,
        truncated_actions: false,
        no_progress: false,
        excluded_actions: Vec::new(),
        static_action: None,
        stats: SearchStats::default(),
    }))
}

/// Under a turn objective, a win the perspective can force is a proof, not
/// an evaluation: the proof search runs first in every world, and a first
/// decision that opens a proven line in all of them is the answer. Anything
/// less falls back to the belief search.
fn proven_decision(
    worlds: &[ObjectivePosition],
    perspective: PlayerId,
    limits: SearchLimits,
    stats: &mut SearchStats,
    table: &mut ProofTable,
) -> Result<Option<BeliefSearchReport<SimulationDecision>>, SearchError<SimulationError>> {
    // A proof that exists is found in a fraction of the budget; the rest
    // stays for the belief search when none is.
    let proof_limits = ProofLimits {
        max_nodes: (limits.max_nodes / 4).max(1_000),
        max_depth: 64,
        work_per_transition: limits.work_per_transition,
        actions_per_node: crate::game::analysis::MAX_SIMULATION_ACTIONS,
        table_entries: 1 << 16,
        deadline: limits.deadline,
    };
    let mut first: Option<SimulationDecision> = None;
    let mut depth = 0_u16;
    for world in worlds {
        let started = std::env::var_os("VIZIER_PROOF_TRACE")
            .is_some()
            .then(std::time::Instant::now);
        let report = prove_with_table(world, perspective, proof_limits, table)?;
        if let Some(started) = started {
            use crate::bot_search::SearchPosition;
            let enumerated = world
                .legal_actions(crate::game::analysis::MAX_SIMULATION_ACTIONS)
                .ok();
            let shape = enumerated.as_ref().map(|actions| {
                (
                    actions.actions.len(),
                    actions.complete,
                    actions.enumeration_complete,
                    world.position().position().progress(perspective),
                )
            });
            let ranked = enumerated.and_then(|actions| actions.actions.first().cloned());
            eprintln!("root edges {shape:?}");
            eprintln!(
                "proof {:?} nodes={} transitions={} hits={} in {:.0}ms | {} | first ranked {:?} | line {:?}",
                report.value,
                report.stats.nodes,
                report.stats.transitions,
                report.stats.cache_hits,
                started.elapsed().as_secs_f64() * 1_000.0,
                world.position().position().proof_key_parts(),
                ranked
                    .map(|decision| format!("{:?}", decision.steps.first().map(|step| &step.kind))),
                report
                    .line
                    .first()
                    .map(|decision| format!("{:?}", decision.steps.first().map(|step| &step.kind))),
            );
        }
        stats.nodes += report.stats.nodes;
        stats.transitions += report.stats.transitions;
        stats.cache_hits += report.stats.cache_hits;
        stats.rules_work += report.stats.rules_work;
        if report.value != ProofValue::Proven {
            return Ok(None);
        }
        let Some(opening) = report.line.first() else {
            return Ok(None);
        };
        if first.as_ref().is_some_and(|first| first != opening) {
            return Ok(None);
        }
        first = Some(opening.clone());
        depth = depth.max(u16::try_from(report.line.len()).unwrap_or(u16::MAX));
    }
    let Some(action) = first else {
        return Ok(None);
    };
    let samples = worlds.len();
    Ok(Some(BeliefSearchReport {
        action: Some(action.clone()),
        candidates: vec![BeliefActionValue {
            action,
            score_sum: i64::from(SearchScore::WIN.value()) * i64::try_from(samples).unwrap_or(1),
            worst: SearchScore::WIN,
            best: SearchScore::WIN,
            proven: true,
        }],
        completed_depth: depth,
        samples,
        interrupted: false,
        truncated_actions: false,
        no_progress: false,
        excluded_actions: Vec::new(),
        static_action: None,
        stats: *stats,
    }))
}

impl MagicEngine {
    /// The player who must act at this game's current decision.
    #[must_use]
    pub fn semantic_actor(&self) -> PlayerId {
        crate::game::analysis::hypothetical::decision_actor(self)
    }

    /// Whether the current decision continues an announcement or boundary
    /// work, so a fresh checkpoint cannot stand at it and a search reaches
    /// it by replaying the recipient's steps since its last checkpoint.
    #[must_use]
    pub const fn semantic_pending(&self) -> bool {
        self.in_flight.is_some() || self.boundary_work.is_some()
    }

    /// The actions the acting recipient may choose at this game's current
    /// decision, named by its own handles as `semantic_dispatch` reads them.
    ///
    /// # Errors
    /// Unsupported mandatory choices fail explicitly.
    pub fn semantic_legal_actions(
        &self,
        limit: usize,
    ) -> Result<SimulationActions, SimulationError> {
        HypotheticalPosition::new(self.clone(), 0, BTreeMap::new()).legal_actions(limit)
    }

    /// Maps an action chosen for this game's acting recipient, over roots
    /// built from its graph, to a command in this game. The action names the
    /// recipient's handles, which this game's own view of the same facts
    /// assigns to its objects. Only the mapping reads this game; the search
    /// never did. An answer to a pending decision resumes the pending
    /// command, so it takes that command's identity instead of `command_id`.
    ///
    /// # Errors
    /// Rejects an action for a player who is not acting, and one this game
    /// cannot bind.
    pub fn semantic_dispatch(
        &self,
        action: &SimulationAction,
        actor: ActorId,
        command_id: ClientCommandId,
    ) -> Result<(MagicCommandMeta, MagicCommand), SimulationError> {
        let position = HypotheticalPosition::new(self.clone(), 0, BTreeMap::new());
        self.dispatch_at(&position, action, actor, command_id)
    }

    /// Maps a step a recipient chose over its player view's handles to a
    /// command in this game, through `projection`, the projection that issued
    /// them. It is refreshed against this game first, so an object an earlier
    /// step of the decision moved keeps the handle the viewer followed it by.
    /// Only the host holds the projection; the view carries its handles, and
    /// no second traversal is asked to number the same objects alike.
    ///
    /// # Errors
    /// As [`Self::semantic_dispatch`], and rejects a projection that is not a
    /// player view's.
    pub fn player_view_dispatch(
        &self,
        projection: &mut crate::ViewerProjection,
        action: &SimulationAction,
        actor: ActorId,
        command_id: ClientCommandId,
    ) -> Result<(MagicCommandMeta, MagicCommand), SimulationError> {
        if projection.purpose() != crate::ProjectionPurpose::PlayerView
            || projection.viewer() != action.player
            || action.player != self.semantic_actor()
        {
            return Err(SimulationError::InvalidAction);
        }
        let view = self.project_with(projection);
        let context = super::super::simulation_actions::Context::from_player_projection(
            self,
            projection.clone(),
            view,
        )?;
        // The issuing PlayerView owns these bindings. Re-projecting through
        // the frozen search context can reject an observed opaque occurrence
        // or give a retained handle a different source.
        let command = super::super::simulation_actions::context_command(&context, action)?;
        *projection = context.into_player_view()?.1;
        Ok(self.dispatch_bound_command(action, actor, command_id, command))
    }

    /// Translate scripted intent through the handles issued by this `PlayerView`.
    /// This does not admit hidden references or submit an action. Production
    /// dispatch rechecks the current prompt and legality.
    ///
    /// # Errors
    /// Rejects foreign projections, actors and unsupported command shapes.
    pub fn player_view_action_for_command(
        &self,
        projection: &mut crate::ViewerProjection,
        player: PlayerId,
        command: &MagicCommand,
    ) -> Result<SimulationAction, SimulationError> {
        if projection.purpose() != crate::ProjectionPurpose::PlayerView
            || projection.viewer() != player
            || player != self.semantic_actor()
        {
            return Err(SimulationError::InvalidAction);
        }
        let view = self.project_with(projection);
        let context = super::super::simulation_actions::Context::from_player_projection(
            self,
            projection.clone(),
            view,
        )?;
        let action = crate::game::analysis::scripted_action::bind(&context, player, command)?;
        *projection = context.into_player_view()?.1;
        Ok(action)
    }

    fn dispatch_at(
        &self,
        position: &HypotheticalPosition,
        action: &SimulationAction,
        actor: ActorId,
        command_id: ClientCommandId,
    ) -> Result<(MagicCommandMeta, MagicCommand), SimulationError> {
        if action.player != position.actor() {
            return Err(SimulationError::InvalidAction);
        }
        let command = super::super::simulation_actions::command(position, action)?;
        Ok(self.dispatch_bound_command(action, actor, command_id, command))
    }

    fn dispatch_bound_command(
        &self,
        action: &SimulationAction,
        actor: ActorId,
        command_id: ClientCommandId,
        command: MagicCommand,
    ) -> (MagicCommandMeta, MagicCommand) {
        (
            MagicCommandMeta {
                match_id: self.match_id(),
                command_id: self
                    .in_flight
                    .as_ref()
                    .map_or(command_id, |pending| pending.meta.command_id),
                actor,
                // The accepted action belongs to the authority; the native
                // continuation still belongs to the decision's subject.
                player: crate::game::analysis::hypothetical::command_seat(self, &command)
                    .unwrap_or(action.player),
                base_revision: self.state.revision,
                origin: CommandOrigin::Player,
            },
            command,
        )
    }

    /// Express an already resolved player command using only the acting
    /// recipient's semantic handles. A client can replay this announcement
    /// continuation from its last permitted checkpoint in an independent engine.
    /// This query neither submits the command nor exports its private IDs.
    ///
    /// # Errors
    /// Rejects a different player, unsupported commands and choices beyond the
    /// bounded public action domain. Callers keep manual payment available when
    /// an announcement cannot be represented; they must not invent a prefix.
    pub fn semantic_action_for_command(
        &self,
        player: PlayerId,
        command: &MagicCommand,
    ) -> Result<SimulationAction, SimulationError> {
        let position = HypotheticalPosition::new(self.clone(), 0, BTreeMap::new());
        if player != position.actor() {
            return Err(SimulationError::InvalidAction);
        }
        // A payment is named whole, never enumerated: bind what it names.
        if let MagicCommand::ChoosePayment {
            choice: crate::ManaPaymentChoice::Pay(selection),
            ..
        } = command
        {
            let context =
                crate::game::analysis::simulation_actions::Context::new(&position, player)?;
            let bind = |object| context.bound_object(object);
            return Ok(SimulationAction {
                player,
                kind: SimulationActionKind::Pay(crate::SimulationPaymentSelection {
                    assist_player: None,
                    assist_amount: None,
                    phyrexian_life: 0,
                    triggered_mana:
                        crate::game::analysis::simulation_triggered_mana::project_payment(
                            &selection.triggered_mana,
                            bind,
                        )?,
                    sources: selection
                        .sources
                        .iter()
                        .map(|source| {
                            Ok(crate::SimulationManaActivation {
                                source: bind(source.source)?,
                                ordinal: source.ability_ordinal,
                                mana: source.mana_kind,
                                sacrifice: source.sacrifice.map(bind).transpose()?,
                                counters_removed: source.counters_removed,
                            })
                        })
                        .collect::<Result<_, SimulationError>>()?,
                    special_sources: selection
                        .special_sources
                        .iter()
                        .map(|effect| context.bound_effect(*effect))
                        .collect::<Result<_, _>>()?,
                    floating: selection.floating.clone(),
                    floating_assignments: selection.floating_assignments.clone(),
                    sacrifices: selection
                        .sacrifices
                        .iter()
                        .map(|object| bind(*object))
                        .collect::<Result<_, _>>()?,
                    counters: selection
                        .counters
                        .iter()
                        .map(|pick| {
                            Ok(super::SemanticCounterOffer {
                                object: bind(pick.object)?,
                                kind: pick.kind,
                            })
                        })
                        .collect::<Result<_, SimulationError>>()?,
                }),
            });
        }
        let actions = position.legal_actions(super::super::MAX_SIMULATION_ACTIONS)?;
        for action in actions.actions {
            if super::super::simulation_actions::command(&position, &action)? == *command {
                return Ok(action);
            }
        }
        Err(SimulationError::InvalidAction)
    }

    /// Bind public payment source identities for a read-only preview. This
    /// does not approve costs or submit the payment; dispatch rechecks those.
    ///
    /// # Errors
    /// Rejects foreign actors, missing references and non-payment steps.
    pub fn semantic_payment_sources(
        &self,
        player: PlayerId,
        steps: &[SimulationAction],
    ) -> Result<Vec<crate::ManaAbilityActivation>, SimulationError> {
        if steps.len() > 32 || steps.iter().any(|step| step.player != player) {
            return Err(SimulationError::InvalidAction);
        }
        let context = crate::game::analysis::simulation_actions::Context::from_engine(
            self,
            &BTreeMap::new(),
            player,
        )?;
        let mut sources = Vec::new();
        for action in steps {
            match &action.kind {
                SimulationActionKind::Pay(selection) => {
                    for source in &selection.sources {
                        sources.push(crate::ManaAbilityActivation {
                            source: context.object(source.source)?,
                            ability_ordinal: source.ordinal,
                            mana_kind: source.mana,
                            sacrifice: source
                                .sacrifice
                                .map(|object| context.object(object))
                                .transpose()?,
                            counters_removed: source.counters_removed,
                        });
                    }
                }
                SimulationActionKind::CommitPayment => {}
                SimulationActionKind::ChooseStartingPlayer { .. }
                | SimulationActionKind::Keep
                | SimulationActionKind::Mulligan
                | SimulationActionKind::PlayLand(_)
                | SimulationActionKind::Cast(_)
                | SimulationActionKind::PlayBackFace(_)
                | SimulationActionKind::Attack { .. }
                | SimulationActionKind::Block(_)
                | SimulationActionKind::Damage(_)
                | SimulationActionKind::SelectCards(_)
                | SimulationActionKind::ChooseDiscardPlacement(_)
                | SimulationActionKind::PaySource { .. }
                | SimulationActionKind::PaySpecial(_)
                | SimulationActionKind::ActivateSpecialMana(_)
                | SimulationActionKind::SpendFloating(_)
                | SimulationActionKind::CancelPayment
                | SimulationActionKind::PayAlternativeLife
                | SimulationActionKind::Bargain
                | SimulationActionKind::Teamwork
                | SimulationActionKind::Kick
                | SimulationActionKind::KickSecond
                | SimulationActionKind::Replicate(_)
                | SimulationActionKind::Buyback
                | SimulationActionKind::Splice { .. }
                | SimulationActionKind::ActivateMana { .. }
                | SimulationActionKind::ActivateAbility { .. }
                | SimulationActionKind::ChooseTarget(_)
                | SimulationActionKind::ChooseTargets(_)
                | SimulationActionKind::CancelTarget
                | SimulationActionKind::ChooseVariables(_)
                | SimulationActionKind::ChooseModes(_)
                | SimulationActionKind::ChooseObject(_)
                | SimulationActionKind::ChooseProliferate { .. }
                | SimulationActionKind::ChooseComponent(_)
                | SimulationActionKind::ChooseManaAbility { .. }
                | SimulationActionKind::SacrificeForPayment(_)
                | SimulationActionKind::RemoveCounterForPayment(_)
                | SimulationActionKind::ChooseTappedState { .. }
                | SimulationActionKind::ChooseBasicLandType(_)
                | SimulationActionKind::ChooseVenture(_)
                | SimulationActionKind::ChooseBoolean(_)
                | SimulationActionKind::ChooseScalar(_)
                | SimulationActionKind::ChooseTextWord { .. }
                | SimulationActionKind::ChooseDamageInterception(_)
                | SimulationActionKind::ChooseReplacement(_)
                | SimulationActionKind::OrderTriggers(_)
                | SimulationActionKind::CancelChoice
                | SimulationActionKind::Pass => return Err(SimulationError::InvalidAction),
            }
        }
        Ok(sources)
    }
}

/// An independent seed for each sampled world.
pub(super) fn world_seed(seed: [u8; 32], index: usize) -> [u8; 32] {
    let mut hash = CanonicalHasher::new(b"vizier-semantic-search-world-v1");
    hash.bytes(&seed);
    hash.u64(index as u64);
    hash.finish().0
}
