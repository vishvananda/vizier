//! One recipient's presentation and rules facts, built from one projection.

use std::collections::{BTreeMap, BTreeSet};

use crate::bot_search::{BotMatchContext, DeckDisclosure};
use crate::recipient::ObservationCursor;
use crate::recipient::history::HistoryPosition;
use crate::state::ZoneKind;
use crate::{
    CardPack, EvaluationPermanent, EvaluationPermanentKind, MagicCommand, MagicEngine, MagicView,
    ProjectionPurpose, RecipientCheckpoint, RecipientCheckpointError, SemanticLocation,
    SimulationError, SimulationEvaluationObservation, ViewerProjection, VisibleComponentId,
    VisibleRulesTextProvenance,
};
use vizier_content_magic::{
    AbilityDefId, CardNameId, FaceDefId, KeywordAbilityId, RulesTextSubstitution,
};
use vizier_core::{ClientCommandId, DecisionId, MatchId, PlayerId, StateRevision};

#[path = "player_view_bindings.rs"]
mod bindings;
#[path = "player_view_fence.rs"]
mod fence;
pub use fence::PlayerViewFence;
#[path = "player_view_text.rs"]
pub(in crate::game) mod text;

/// One effective text ingredient, in the renderer's input order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisibleAbilityText {
    pub ability: AbilityDefId,
    pub provenance: VisibleRulesTextProvenance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisibleKeywordText {
    pub keyword: KeywordAbilityId,
    pub provenance: VisibleRulesTextProvenance,
}

/// Typed current-object text inputs. The client renders with content pinned
/// by the view's hash; this recipe neither authorizes a choice nor parses text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VisibleTextRecipe {
    pub face: FaceDefId,
    pub effective_name: CardNameId,
    pub abilities: Vec<VisibleAbilityText>,
    pub keywords: Vec<VisibleKeywordText>,
    pub substitutions: Vec<RulesTextSubstitution>,
}

/// The visible choice's identity, not the private continuation that owns it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerViewDecisionScope {
    pub id: DecisionId,
    pub revision: StateRevision,
    pub subject: PlayerId,
    pub authority: PlayerId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerView {
    match_id: MatchId,
    projection_epoch: u64,
    view: MagicView,
    recipient: RecipientCheckpoint,
    text_recipes: BTreeMap<u64, VisibleTextRecipe>,
    trigger_text_recipes: BTreeMap<u32, VisibleTextRecipe>,
    evaluation_permanents: Option<BTreeMap<u64, EvaluationPermanentKind>>,
    decision_parent: Option<ClientCommandId>,
    decision_scope: Option<PlayerViewDecisionScope>,
    deck_context: Option<BotMatchContext>,
    history_rebind: Option<crate::RecipientHistoryRebind>,
    native_object_coin_receipt: Option<crate::ObjectCoinReceipt>,
    native_called_coin_receipt: Option<crate::CalledCoinReceipt>,
    native_library_mill_receipt: Option<crate::LibraryMillReceipt>,
    native_milled_selection_receipt: Option<crate::MilledSelectionReceipt>,
    history_admission: Option<crate::AdmittedPlayerViewHistory>,
}

impl PlayerView {
    /// Evidence admitted for this exact containing view and issued delivery.
    #[must_use]
    pub const fn history_admission(&self) -> Option<&crate::AdmittedPlayerViewHistory> {
        self.history_admission.as_ref()
    }

    /// Restore portable bindings against this graph before admitting evidence.
    /// # Errors
    /// Rejects out-of-domain, foreign or ambiguous graph-local mappings.
    pub fn with_history_rebind_record(
        mut self,
        record: crate::RecipientHistoryRebindRecord,
    ) -> Result<Self, PlayerViewError> {
        self.history_rebind = Some(
            crate::RecipientHistoryRebind::restore(record, self.recipient.graph())
                .map_err(PlayerViewError::History)?,
        );
        self.history_admission = None;
        Ok(self)
    }

    pub(in crate::game) fn take_native_object_coin_receipt(
        &mut self,
    ) -> Option<crate::ObjectCoinReceipt> {
        self.native_object_coin_receipt.take()
    }

    pub(in crate::game) fn take_native_library_mill_receipt(
        &mut self,
    ) -> Option<crate::LibraryMillReceipt> {
        self.native_library_mill_receipt.take()
    }

    pub(in crate::game) fn take_native_called_coin_receipt(
        &mut self,
    ) -> Option<crate::CalledCoinReceipt> {
        self.native_called_coin_receipt.take()
    }

    pub(in crate::game) fn take_native_milled_selection_receipt(
        &mut self,
    ) -> Option<crate::MilledSelectionReceipt> {
        self.native_milled_selection_receipt.take()
    }

    pub(in crate::game) fn install_history_admission(
        mut self,
        admission: crate::AdmittedPlayerViewHistory,
        recovered: Option<Vec<crate::SemanticHistoryFact>>,
    ) -> Result<Self, crate::PlayerViewHistoryError> {
        if crate::PlayerViewHistoryBoundary::from_view(&self, admission.boundary().delivery)
            != admission.boundary()
            || self.history_rebind.as_ref() != Some(admission.rebind())
        {
            return Err(crate::PlayerViewHistoryError::Scope);
        }
        if let Some(facts) = recovered {
            let mut graph = self.recipient.graph().clone();
            graph.rules_history = facts;
            self.recipient = RecipientCheckpoint::new(
                self.recipient.knowledge().clone(),
                graph,
                self.recipient.rights().clone(),
            )
            .map_err(crate::PlayerViewHistoryError::Checkpoint)?;
            bindings::validate(&self.view, self.recipient.graph())
                .map_err(|_| crate::PlayerViewHistoryError::Scope)?;
        }
        self.recipient
            .install_object_coin_receipt(admission.object_coin_receipt().cloned());
        self.recipient
            .install_called_coin_receipt(admission.called_coin_receipt().cloned());
        self.recipient
            .install_library_mill_receipt(admission.library_mill_receipt());
        self.recipient
            .install_milled_selection_receipt(admission.milled_selection_receipt().cloned());
        self.history_admission = Some(admission);
        Ok(self)
    }
    /// Stream-to-graph bindings captured by this exact export. Wire export
    /// additionally requires containing-view history admission.
    #[must_use]
    pub const fn history_rebind(&self) -> Option<&crate::RecipientHistoryRebind> {
        self.history_rebind.as_ref()
    }

    #[must_use]
    pub const fn match_id(&self) -> MatchId {
        self.match_id
    }

    #[must_use]
    pub const fn projection_epoch(&self) -> u64 {
        self.projection_epoch
    }

    #[must_use]
    pub const fn view(&self) -> &MagicView {
        &self.view
    }

    #[must_use]
    pub const fn recipient(&self) -> &RecipientCheckpoint {
        &self.recipient
    }

    #[must_use]
    pub const fn text_recipes(&self) -> &BTreeMap<u64, VisibleTextRecipe> {
        &self.text_recipes
    }

    #[must_use]
    pub const fn trigger_text_recipes(&self) -> &BTreeMap<u32, VisibleTextRecipe> {
        &self.trigger_text_recipes
    }

    /// Rules-derived evaluator facts bound to the same battlefield handles.
    #[must_use]
    pub const fn evaluation_permanents(&self) -> Option<&BTreeMap<u64, EvaluationPermanentKind>> {
        self.evaluation_permanents.as_ref()
    }

    /// Attach one complete report for the visible battlefield. No second
    /// object namespace or independent card identity enters the player view.
    ///
    /// # Errors
    /// Rejects a missing, extra or duplicate battlefield handle.
    pub fn with_evaluation_permanents(
        mut self,
        facts: BTreeMap<u64, EvaluationPermanentKind>,
    ) -> Result<Self, PlayerViewError> {
        let visible = self
            .view
            .battlefield
            .iter()
            .map(|permanent| permanent.handle)
            .collect::<BTreeSet<_>>();
        if visible != facts.keys().copied().collect::<BTreeSet<_>>() {
            return Err(PlayerViewError::Evaluation);
        }
        self.evaluation_permanents = Some(facts);
        Ok(self)
    }

    /// Build the bot's existing evaluator input from this recipient view.
    ///
    /// # Errors
    /// Rejects a view without its complete rules-derived battlefield report.
    pub fn evaluation_observation(
        &self,
    ) -> Result<SimulationEvaluationObservation, PlayerViewError> {
        let facts = self
            .evaluation_permanents
            .as_ref()
            .ok_or(PlayerViewError::Evaluation)?;
        let permanents = self
            .view
            .battlefield
            .iter()
            .map(|visible| {
                Ok(EvaluationPermanent {
                    controller: visible.controller,
                    tapped: visible.tapped,
                    kind: facts
                        .get(&visible.handle)
                        .ok_or(PlayerViewError::Evaluation)?
                        .clone(),
                })
            })
            .collect::<Result<Vec<_>, PlayerViewError>>()?;
        let opening_hands = self
            .recipient
            .graph()
            .players
            .iter()
            .map(|player| (player.id, player.opening_hand))
            .collect();
        let floating_mana = self
            .recipient
            .graph()
            .players
            .iter()
            .map(|player| {
                (
                    player.id,
                    player
                        .mana
                        .iter()
                        .map(|unit| unit.amount.get().clamp(0, 1_000))
                        .sum(),
                )
            })
            .collect();
        Ok(SimulationEvaluationObservation {
            view: self.view.clone(),
            opening_hands,
            permanents,
            floating_mana,
        })
    }

    /// The command whose in-progress continuation owns this view's choice.
    #[must_use]
    pub const fn decision_parent(&self) -> Option<ClientCommandId> {
        self.decision_parent
    }

    /// Fence a response to the exact choice rendered by this view.
    #[must_use]
    pub const fn decision_scope(&self) -> Option<PlayerViewDecisionScope> {
        self.decision_scope
    }

    /// Match-pinned deck facts the recipient may use for planning.
    #[must_use]
    pub const fn deck_context(&self) -> Option<&BotMatchContext> {
        self.deck_context.as_ref()
    }

    /// Attaches match-owned memory to the already-built recipient graph. This
    /// adds no projection or identity namespace and accepts no client evidence.
    /// The caller owns authentication and continuity of the private source.
    /// # Errors
    /// Rejects scope, missing current observations or graph disagreement.
    pub fn with_recipient_knowledge(
        mut self,
        knowledge: crate::recipient::knowledge_batch::RecipientKnowledge,
    ) -> Result<Self, PlayerViewError> {
        self.recipient = self
            .recipient
            .with_knowledge(knowledge)
            .map_err(PlayerViewError::Checkpoint)?;
        self.history_admission = None;
        Ok(self)
    }

    /// Attaches one recipient-permitted disclosure to this existing view.
    /// The host derives it from immutable starting cards and pinned policy;
    /// no second object namespace or gameplay projection is constructed.
    ///
    /// # Errors
    /// Rejects other content, participants, or a missing exact self-list.
    pub fn with_deck_context(
        mut self,
        pack: &CardPack,
        context: BotMatchContext,
    ) -> Result<Self, PlayerViewError> {
        if context.bound_to(pack).is_err()
            || context.format_policy_hash().is_none()
            || context
                .seats()
                .map(|(player, _)| player)
                .collect::<BTreeSet<_>>()
                != self
                    .recipient
                    .graph()
                    .players
                    .iter()
                    .map(|player| player.id)
                    .collect::<BTreeSet<_>>()
            || !matches!(
                context.disclosure(self.view.viewer),
                Some(DeckDisclosure::Exact(_))
            )
            || !matches!(
                context.sideboard_disclosure(self.view.viewer),
                Some(DeckDisclosure::Exact(_))
            )
        {
            return Err(PlayerViewError::DeckContext);
        }
        self.deck_context = Some(context);
        Ok(self)
    }

    /// Reconstitutes one validated player-view boundary after decoding.
    ///
    /// # Errors
    /// Rejects scope or identity disagreement, a missing continuation parent,
    /// and text recipes not bound to visible text-bearing objects.
    pub fn from_parts(
        pack: &CardPack,
        match_id: MatchId,
        projection_epoch: u64,
        view: MagicView,
        recipient: RecipientCheckpoint,
        recipes: (
            BTreeMap<u64, VisibleTextRecipe>,
            BTreeMap<u32, VisibleTextRecipe>,
        ),
        decision_parent: Option<ClientCommandId>,
    ) -> Result<Self, PlayerViewError> {
        let (text_recipes, trigger_text_recipes) = recipes;
        let scope = recipient.knowledge().cursor().record().scope;
        let decision_scope = visible_decision(&view)?;
        let has_visible_decision = decision_scope.is_some();
        if projection_epoch == 0
            || scope.session != match_id.0
            || scope.recipient != view.viewer
            || scope.rules != pack.ruleset().hash()
            || scope.content != pack.canonical_hash()
            || (has_visible_decision != decision_parent.is_some())
        {
            return Err(PlayerViewError::Scope);
        }
        if has_visible_decision
            && recipient.graph().pending
            && recipient.graph().pending_continuation_count() == 0
        {
            crate::fault_capture::note_subject(|| {
                "recipient graph missing continuation for a visible decision".to_owned()
            });
            return Err(PlayerViewError::Graph(SimulationError::IncompleteKnowledge));
        }
        if view.component.as_ref().is_some_and(|decision| {
            decision
                .candidates
                .iter()
                .enumerate()
                .any(|(index, candidate)| {
                    u32::try_from(index + 1)
                        .ok()
                        .is_none_or(|id| candidate.component != VisibleComponentId::Recipient(id))
                })
        }) {
            return Err(PlayerViewError::InconsistentFact(
                "decision.component.identity",
            ));
        }
        bindings::validate(&view, recipient.graph())?;
        bindings::validate_pinned_offers(&view, recipient.graph(), pack)?;
        let mut text_handles = BTreeSet::new();
        for visible in &view.battlefield {
            if !visible.face_down {
                text_handles.insert(visible.handle);
            }
            if visible.face_down == text_recipes.contains_key(&visible.handle) {
                return Err(PlayerViewError::TextRecipe(visible.handle));
            }
        }
        for visible in &view.stack {
            if !visible.face_down {
                text_handles.insert(visible.handle);
            }
            if needs_stack_text_recipe(visible) && !text_recipes.contains_key(&visible.handle) {
                return Err(PlayerViewError::TextRecipe(visible.handle));
            }
        }
        let catalog = pack.catalog();
        for (handle, recipe) in &text_recipes {
            if *handle == 0 || !text_handles.contains(handle) {
                return Err(PlayerViewError::TextRecipe(*handle));
            }
            if !valid_text_recipe(catalog, recipe) {
                return Err(PlayerViewError::TextRecipe(*handle));
            }
        }
        let candidates = view
            .trigger_order
            .as_ref()
            .map(|order| &order.candidates[..])
            .unwrap_or_default();
        if candidates
            .iter()
            .filter(|candidate| candidate.ability.is_some())
            .map(|candidate| candidate.id)
            .collect::<BTreeSet<_>>()
            != trigger_text_recipes
                .keys()
                .copied()
                .collect::<BTreeSet<_>>()
        {
            return Err(PlayerViewError::TriggerTextRecipe(0));
        }
        for candidate in candidates {
            if candidate.ability.is_none() {
                if !candidate.rules_text.is_empty() || candidate.rules_text_complete {
                    return Err(PlayerViewError::TriggerTextRecipe(candidate.id));
                }
                continue;
            }
            let recipe = &trigger_text_recipes[&candidate.id];
            if !candidate.rules_text.is_empty()
                || candidate.rules_text_complete
                || !valid_text_recipe(catalog, recipe)
                || recipe.abilities.len() != 1
                || Some(recipe.abilities[0].ability) != candidate.ability
                || !recipe.keywords.is_empty()
            {
                return Err(PlayerViewError::TriggerTextRecipe(candidate.id));
            }
        }
        Ok(Self {
            match_id,
            projection_epoch,
            view,
            recipient,
            text_recipes,
            trigger_text_recipes,
            evaluation_permanents: None,
            decision_parent,
            decision_scope,
            deck_context: None,
            history_rebind: None,
            native_object_coin_receipt: None,
            native_called_coin_receipt: None,
            native_library_mill_receipt: None,
            native_milled_selection_receipt: None,
            history_admission: None,
        })
    }
}

fn valid_text_recipe(
    catalog: &vizier_content_magic::DefinitionCatalog,
    recipe: &VisibleTextRecipe,
) -> bool {
    catalog.face(recipe.face).is_some()
        && catalog
            .registries
            .card_names
            .get(recipe.effective_name)
            .is_some()
        && recipe
            .abilities
            .iter()
            .all(|item| catalog.ability(item.ability).is_some())
        && recipe
            .keywords
            .iter()
            .all(|item| catalog.registries.keywords.get(item.keyword).is_some())
}

fn needs_stack_text_recipe(visible: &crate::VisibleStackObject) -> bool {
    !visible.face_down
        && (visible.rules_text_complete
            || visible.object_kind == Some(crate::VisibleStackObjectKind::Spell)
            || visible.source_definition.is_some())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerViewError {
    /// Dungeon markers and completion history need paired recipient-root admission.
    Projection,
    Evaluation,
    Scope,
    Graph(SimulationError),
    Checkpoint(RecipientCheckpointError),
    /// An actionable UI handle has no recipient graph identity.
    UnboundHandle(u64),
    /// A visible card fact disagrees with the same graph identity.
    InconsistentFact(&'static str),
    /// A visible text-bearing object lacks its typed rendering inputs.
    TextRecipe(u64),
    /// A trigger-order candidate lacks its typed rendering inputs.
    TriggerTextRecipe(u32),
    /// Deck disclosure does not match this view's recipient or pinned content.
    DeckContext,
    History(crate::HistorySourceError),
}

impl MagicEngine {
    /// Builds UI and recipient rules facts under the same projection handles.
    /// The complete result can become the client export once recipient graph
    /// coverage and the shared transport are ready for cutover.
    ///
    /// # Errors
    /// Rejects a projection other than `for_player_view`, a mismatched cursor, or
    /// recipient facts that cannot yet represent this position.
    pub fn player_view(
        &self,
        projection: &mut ViewerProjection,
        cursor: ObservationCursor,
        location: impl FnMut(vizier_core::PlayerId, ZoneKind) -> Option<SemanticLocation>,
    ) -> Result<PlayerView, PlayerViewError> {
        self.build_player_view(projection, cursor, location, None)
    }

    /// Builds the single view and captures its graph-local history bindings
    /// from the same export. The registry must already hold primitive evidence.
    /// The owner supplies its accepted history head separately from knowledge
    /// and must establish that it belongs to this engine boundary.
    ///
    /// # Errors
    /// Rejects foreign/rotated registries and unobserved required anchors.
    /// Failure leaves the caller's projection unchanged.
    pub fn player_view_with_history(
        &self,
        projection: &mut ViewerProjection,
        cursor: ObservationCursor,
        location: impl FnMut(PlayerId, ZoneKind) -> Option<SemanticLocation>,
        history: &crate::RecipientHistoryBindings,
        history_position: HistoryPosition,
    ) -> Result<PlayerView, PlayerViewError> {
        history
            .check_scope(self, projection)
            .map_err(PlayerViewError::History)?;
        history
            .check_position(history_position)
            .map_err(PlayerViewError::History)?;
        let mut staged = projection.clone();
        let view = self.build_player_view(
            &mut staged,
            cursor,
            location,
            Some((history, history_position)),
        )?;
        *projection = staged;
        Ok(view)
    }

    fn build_player_view(
        &self,
        projection: &mut ViewerProjection,
        cursor: ObservationCursor,
        location: impl FnMut(PlayerId, ZoneKind) -> Option<SemanticLocation>,
        history: Option<(&crate::RecipientHistoryBindings, HistoryPosition)>,
    ) -> Result<PlayerView, PlayerViewError> {
        let _span = crate::state::profile::span("player_view");
        let viewer = projection.viewer();
        if projection.purpose() != ProjectionPurpose::PlayerView || self.player(viewer).is_none() {
            return Err(PlayerViewError::Projection);
        }
        if self
            .cost_query_regions
            .as_ref()
            .is_some_and(|domain| domain.has_compacted_library_positions())
        {
            return Err(PlayerViewError::Graph(
                crate::SimulationError::IncompleteKnowledge,
            ));
        }
        let scope = cursor.record().scope;
        if scope.session != self.match_id().0
            || scope.recipient != viewer
            || scope.content != self.card_pack().canonical_hash()
            || scope.rules != self.card_pack().ruleset().hash()
        {
            return Err(PlayerViewError::Scope);
        }
        let view = self.project_with(projection);
        if let Some((history, _)) = history {
            // Projection may discover a shuffle's hidden-region epoch change
            // here. Pre-export scope checking alone cannot fence that rotation.
            history
                .check_scope(self, projection)
                .map_err(PlayerViewError::History)?;
        }
        let (mut view, graph, history_rebind) =
            super::analysis::projected_graph(self, projection, view, history)
                .map_err(PlayerViewError::Graph)?;
        let recipient = RecipientCheckpoint::new(
            self.recipient_knowledge_export(viewer, cursor, location)
                .map_err(RecipientCheckpointError::Knowledge)
                .map_err(PlayerViewError::Checkpoint)?,
            graph,
            self.recipient_hidden_rights(viewer)
                .map_err(RecipientCheckpointError::Knowledge)
                .map_err(PlayerViewError::Checkpoint)?,
        )
        .map_err(PlayerViewError::Checkpoint)?;
        let text_recipes =
            text::recipes(self, projection, &view).map_err(PlayerViewError::TextRecipe)?;
        let trigger_text_recipes = text::trigger_recipes(self, projection, &view)
            .map_err(PlayerViewError::TriggerTextRecipe)?;
        if let Some(decision) = &mut view.component {
            for (index, candidate) in decision.candidates.iter_mut().enumerate() {
                let id = u32::try_from(index + 1).map_err(|_| PlayerViewError::Scope)?;
                candidate.component = VisibleComponentId::Recipient(id);
            }
        }
        let decision_parent = if visible_decision(&view)?.is_some() {
            self.pending_command_id()
        } else {
            None
        };
        let facts = super::analysis::evaluation_permanents_with(
            self,
            |object| object,
            |object, permanent| {
                projection
                    .issued_handle(object)
                    .map(|handle| (handle, permanent.kind))
                    .ok_or(PlayerViewError::Evaluation)
            },
        )
        .into_iter()
        .collect::<Result<BTreeMap<_, _>, _>>()?;
        let mut result = PlayerView::from_parts(
            self.card_pack(),
            self.match_id(),
            projection.epoch(),
            view,
            recipient,
            (text_recipes, trigger_text_recipes),
            decision_parent,
        )?
        .with_evaluation_permanents(facts)?;
        if history_rebind.is_some() {
            result.native_called_coin_receipt = self
                .called_coin_receipt(&result, projection)
                .map_err(|_| PlayerViewError::Graph(crate::SimulationError::InvalidObservation))?;
            result.native_object_coin_receipt = self
                .object_coin_receipt(&result, projection)
                .map_err(|_| PlayerViewError::Graph(crate::SimulationError::InvalidObservation))?;
        }
        if history_rebind.is_some() {
            result.native_library_mill_receipt = self
                .library_mill_receipt(&result, projection)
                .map_err(|_| PlayerViewError::Graph(crate::SimulationError::InvalidObservation))?;
            result.native_milled_selection_receipt = self
                .milled_selection_receipt(&result, projection)
                .map_err(|_| PlayerViewError::Graph(crate::SimulationError::InvalidObservation))?;
        }
        result.history_rebind = history_rebind;
        Ok(result)
    }

    /// Resolve a recipient-scoped outside-game choice only against the same
    /// still-current private decision. The view never exports component IDs.
    ///
    /// # Errors
    /// Rejects a stale view, changed candidate set or absent choice ID.
    pub fn player_view_component_command(
        &self,
        view: &PlayerView,
        choice_id: u32,
    ) -> Result<MagicCommand, PlayerViewError> {
        if view.match_id != self.match_id()
            || view.view.revision != self.state.revision
            || view.decision_parent != self.pending_command_id()
        {
            return Err(PlayerViewError::Scope);
        }
        let visible = view.view.component.as_ref().ok_or(PlayerViewError::Scope)?;
        let current = self
            .project_component(view.view.viewer)
            .ok_or(PlayerViewError::Scope)?;
        if visible.id != current.id
            || visible.revision != current.revision
            || visible.subject != current.subject
            || visible.authority != current.authority
            || visible.candidates.len() != current.candidates.len()
        {
            return Err(PlayerViewError::Scope);
        }
        let index = usize::try_from(choice_id.checked_sub(1).ok_or(PlayerViewError::Scope)?)
            .map_err(|_| PlayerViewError::Scope)?;
        for (ordinal, (presented, private)) in visible
            .candidates
            .iter()
            .zip(&current.candidates)
            .enumerate()
        {
            if presented.component
                != VisibleComponentId::Recipient(
                    u32::try_from(ordinal + 1).map_err(|_| PlayerViewError::Scope)?,
                )
                || presented.definition != private.definition
            {
                return Err(PlayerViewError::Scope);
            }
        }
        let Some(VisibleComponentId::Host(component)) = current
            .candidates
            .get(index)
            .map(|candidate| candidate.component)
        else {
            return Err(PlayerViewError::Scope);
        };
        Ok(MagicCommand::ChooseComponent {
            decision_id: visible.id,
            decision_revision: visible.revision,
            component,
        })
    }
}

fn visible_decision(view: &MagicView) -> Result<Option<PlayerViewDecisionScope>, PlayerViewError> {
    let mut seen = None;
    macro_rules! check {
        ($field:expr) => {
            if let Some(decision) = &$field {
                if seen.is_some() || decision.authority != view.viewer {
                    return Err(PlayerViewError::Scope);
                }
                seen = Some(PlayerViewDecisionScope {
                    id: decision.id,
                    revision: decision.revision,
                    subject: decision.subject,
                    authority: decision.authority,
                });
            }
        };
    }
    check!(view.venture);
    check!(view.proliferate);
    check!(view.variable);
    check!(view.mode);
    check!(view.decision);
    check!(view.object_choice);
    check!(view.value_choice);
    check!(view.tap_state);
    check!(view.basic_land_type);
    check!(view.text_word);
    check!(view.mana_ability);
    check!(view.damage_order);
    check!(view.replacement);
    check!(view.object_group);
    check!(view.component);
    check!(view.trigger_order);
    check!(view.discard_placement);
    check!(view.payment);
    Ok(seen)
}

#[cfg(test)]
#[path = "player_view_tests.rs"]
mod tests;
