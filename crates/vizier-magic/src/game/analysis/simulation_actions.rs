//! Semantic choices translated to commands only inside the hypothetical engine.
#[path = "simulation_assist_payment.rs"]
mod assist_payment;

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use vizier_core::{Hash256, ObjectId, PlayerId};

use super::{HypotheticalPosition, SimulationError};
use crate::state::{DecisionValue, EffectId, GameInt, ModeId, TextWordSubstitution, VariableId};
use crate::{
    AnalysisHandle, BlockAssignment, CombatDamageChoice, CombatDamageTarget, MagicCommand,
    MagicEngine, MagicView, ManaPaymentChoice, SemanticEffectHandle, ViewerProjection,
    VisibleActionKind,
};
use vizier_content_magic::BasicLandType;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SimulationAction {
    pub player: PlayerId,
    pub kind: SimulationActionKind,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum SimulationActionKind {
    ChooseStartingPlayer {
        on_play: bool,
    },
    Keep,
    Mulligan,
    PlayLand(AnalysisHandle),
    Cast(AnalysisHandle),
    PlayBackFace(AnalysisHandle),
    Attack {
        attacker_defenders: Vec<(AnalysisHandle, SimulationTarget)>,
        attackers: Vec<AnalysisHandle>,
        defender: PlayerId,
    },
    Block(Vec<(AnalysisHandle, AnalysisHandle)>),
    Damage(Vec<SimulationDamage>),
    SelectCards(Vec<AnalysisHandle>),
    /// Ordered subset of discarded cards placed on their owners' libraries.
    ChooseDiscardPlacement(Vec<AnalysisHandle>),
    /// A source a payment may activate. With [`Self::PaySpecial`],
    /// [`Self::SpendFloating`] and [`Self::SacrificeForPayment`], a part the search stages
    /// while it walks the ways to pay; none is a command, and a decision
    /// pays with one [`Self::Pay`].
    PaySource {
        source: AnalysisHandle,
        ordinal: u32,
        mana: Option<crate::state::ManaPick>,
        sacrifice: Option<AnalysisHandle>,
        counters_removed: Option<u32>,
        accepted: Option<Vec<super::SemanticTriggeredManaSelection>>,
    },
    /// An offered effect-based mana source, bound through the recipient graph.
    /// The same handle may be staged again while production still offers it.
    PaySpecial(SemanticEffectHandle),
    /// An offered effect-based special action. Search enumerates known mana
    /// producers; observed human actions bind any currently offered effect.
    ActivateSpecialMana(SemanticEffectHandle),
    /// Pays what the payment has staged: nothing, outside the search's walk.
    CommitPayment,
    /// One mana of the payer's floating mana: the unit at this index in
    /// their pool. A payment spends floating mana only as chosen.
    SpendFloating(u32),
    CancelPayment,
    /// Elect the currently offered life cost in place of a mana payment.
    PayAlternativeLife,
    /// Select the offered optional kicker cost without spending resources.
    Bargain,
    Teamwork,
    Kick,
    KickSecond,
    Replicate(vizier_content_magic::AbilityDefId),
    Buyback,
    Splice {
        source: AnalysisHandle,
        ordinal: u32,
    },
    /// The whole payment at once.
    Pay(super::SimulationPaymentSelection),
    ActivateMana {
        source: AnalysisHandle,
        ordinal: u32,
        mana: Option<crate::state::ManaPick>,
        accepted: Option<Vec<super::SemanticTriggeredManaSelection>>,
    },
    ActivateAbility {
        source: AnalysisHandle,
        ordinal: u32,
    },
    ChooseTarget(SimulationTarget),
    /// A complete answer to a target prompt with several groups, or a group
    /// that takes several targets, in the prompt's group order.
    ChooseTargets(Vec<super::SemanticTargetGroup>),
    CancelTarget,
    /// Values for a spell or ability's variables, such as `X`.
    ChooseVariables(Vec<(VariableId, GameInt)>),
    ChooseModes(Vec<ModeId>),
    /// One object for a prompt that is not a target, such as a sacrifice
    /// paid for a mana ability.
    ChooseObject(AnalysisHandle),
    ChooseProliferate {
        objects: Vec<AnalysisHandle>,
        players: Vec<PlayerId>,
    },
    /// An outside-game choice keyed by card definition, never component ID.
    ChooseComponent(vizier_content_magic::CardDefId),
    /// A mana ability production asks the player to pick during resolution.
    ChooseManaAbility {
        source: AnalysisHandle,
        ordinal: u32,
        mana: Option<crate::state::ManaPick>,
    },
    /// A permanent sacrificed for an additional cost during payment.
    SacrificeForPayment(AnalysisHandle),
    /// One counter named for a cost of counters of any kind.
    RemoveCounterForPayment(super::SemanticCounterOffer),
    ChooseTappedState {
        target: AnalysisHandle,
        tapped: bool,
    },
    ChooseBasicLandType(BasicLandType),
    ChooseVenture(crate::VentureOption),
    ChooseBoolean(bool),
    ChooseScalar(DecisionValue),
    ChooseTextWord {
        target: AnalysisHandle,
        substitution: TextWordSubstitution,
    },
    /// Which prevention or redirection effect applies next, by option id.
    ChooseDamageInterception(u32),
    /// Which replacement effect applies next, by option id.
    ChooseReplacement(u32),
    /// Triggers bottom to top, by the prompt's option ids.
    OrderTriggers(Vec<u32>),
    /// Cancels whichever cancelable prompt is open, other than a target
    /// choice or a payment, which have their own cancellations.
    CancelChoice,
    Pass,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum SimulationTarget {
    Card(AnalysisHandle),
    Player(PlayerId),
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SimulationDamage {
    pub source: AnalysisHandle,
    pub target: SimulationTarget,
    pub amount: i64,
}

pub const MAX_SIMULATION_ACTIONS: usize = 1024;

pub struct SimulationActions {
    pub actions: Vec<SimulationAction>,
    /// Full rules-choice coverage, required before treating a singleton as forced.
    pub complete: bool,
    /// Exhausted the selected independent API domain before enumeration bounds.
    /// Retired conveniences may make `complete` false while this remains true.
    /// This does not certify full-game completeness or forced play.
    pub enumeration_complete: bool,
}

pub(super) struct Context {
    pub view: MagicView,
    pub(super) payment_costs_satisfied: Option<bool>,
    pub(super) phyrexian_payment: Vec<super::SimulationPaymentSelection>,
    /// Lethal damage for each object a combat damage offer names, by visible
    /// handle, from the production owner the assignment validator uses.
    pub(super) lethal_damage: BTreeMap<u64, i64>,
    pub(super) combat_damage_amounts: BTreeMap<u64, i64>,
    /// The class of every bound permanent the rules cannot tell from
    /// another: the same card, characteristics, status, counters,
    /// designations and applicable effects, with nothing attached. Two
    /// permanents of one class are interchangeable in a declaration, so a
    /// search declares with the first of a class rather than with each.
    pub(super) classes: BTreeMap<AnalysisHandle, Hash256>,
    /// For an open trigger order, the class of each candidate in request
    /// order: what triggered, from a source of what class, capturing what.
    /// Two of one class resolve alike, so an order that only swaps them is
    /// the same order.
    pub(super) trigger_classes: Vec<Hash256>,
    /// For a choice of one object at a time, the definition and owner of
    /// each card chosen so far.
    pub(super) chosen_cards: Vec<(vizier_content_magic::CardDefId, PlayerId)>,
    /// For a pending selection with a condition on its answer, the answers
    /// that the generator offers.
    pub(super) tested_selection: Option<Vec<Vec<ObjectId>>>,
    /// For an open text-word choice, the substitutions that change its
    /// target. The rest leave the target exactly as it was, so each is the
    /// same decision as any other; a search reads the first of them only.
    pub(super) text_word_changes: Option<Vec<crate::state::TextWordSubstitution>>,
    /// For an open target decision of a position that prunes targets, what
    /// its ability does to the target of each group, by group id.
    pub(super) target_outcomes: BTreeMap<u32, super::simulation_target_outcome::TargetOutcome>,
    projection: ViewerProjection,
    bindings: BTreeMap<AnalysisHandle, ObjectId>,
    handles: BTreeMap<ObjectId, AnalysisHandle>,
    /// Only effect-based mana sources currently offered to this recipient.
    effect_bindings: BTreeMap<SemanticEffectHandle, EffectId>,
    special_mana: BTreeSet<EffectId>,
}

impl Context {
    /// UI quotes alone request full details. The cached bot/search context
    /// retains its reduced projection and does not construct prose or details.
    pub(super) fn for_preview(
        position: &HypotheticalPosition,
        mut projection: ViewerProjection,
    ) -> Result<Self, SimulationError> {
        let mut view = position.engine.project_with(&mut projection);
        position.engine.apply_cost_query_counts(&mut view)?;
        Self::from_projected_with_domain(
            &position.engine,
            &position.root_bindings,
            projection,
            view,
            false,
            None,
        )
    }

    pub(super) fn preview_text(
        &self,
        engine: &MagicEngine,
    ) -> Result<BTreeMap<u64, crate::VisibleTextRecipe>, SimulationError> {
        crate::game::player_view::text::recipes(engine, &self.projection, &self.view)
            .map_err(|_| SimulationError::IncompleteKnowledge)
    }

    pub fn new(
        position: &HypotheticalPosition,
        viewer: PlayerId,
    ) -> Result<Arc<Self>, SimulationError> {
        // Cache only the decision actor, bounding retained projection memory to
        // one view and keeping other viewers' handles isolated. Failed builds
        // are never installed. HypotheticalPosition clears this before mutation.
        let cacheable = viewer == position.actor();
        if cacheable && let Some(context) = position.action_context.get() {
            return Ok(Arc::clone(context));
        }
        let mut context = Self::from_engine(&position.engine, &position.root_bindings, viewer)?;
        if position.prune_targets {
            context.target_outcomes =
                super::simulation_target_outcome::target_outcomes(&position.engine);
        }
        let context = Arc::new(context);
        if cacheable {
            let _ = position.action_context.set(Arc::clone(&context));
        }
        Ok(context)
    }

    pub fn from_engine(
        engine: &MagicEngine,
        root_bindings: &BTreeMap<AnalysisHandle, ObjectId>,
        viewer: PlayerId,
    ) -> Result<Self, SimulationError> {
        Self::from_engine_with_domain(engine, root_bindings, viewer, false)
    }

    fn from_engine_with_domain(
        engine: &MagicEngine,
        root_bindings: &BTreeMap<AnalysisHandle, ObjectId>,
        viewer: PlayerId,
        semantic: bool,
    ) -> Result<Self, SimulationError> {
        let _span = crate::state::profile::span("context");
        let mut projection = if semantic {
            ViewerProjection::for_search(viewer, 1)
        } else {
            ViewerProjection::for_search_oneshot(viewer, 1)
        };
        let mut view = engine.project_with(&mut projection);
        engine.apply_cost_query_counts(&mut view)?;
        Self::from_projected_with_domain(engine, root_bindings, projection, view, semantic, None)
    }

    fn from_projected_with_domain(
        engine: &MagicEngine,
        root_bindings: &BTreeMap<AnalysisHandle, ObjectId>,
        mut projection: ViewerProjection,
        view: MagicView,
        semantic: bool,
        visible: Option<Vec<u64>>,
    ) -> Result<Self, SimulationError> {
        // Cost roots bind observed opaque occurrences without assigning a
        // printed identity. Search still requires its declared hypothesis.
        let semantic = semantic || engine.cost_query_regions.is_some();
        let mut bindings = root_bindings.clone();
        let mut handles = bindings
            .iter()
            .map(|(handle, object)| (*object, *handle))
            .collect::<BTreeMap<_, _>>();
        let mut next = bindings.keys().map(|handle| handle.0).max().unwrap_or(0);
        let span_bindings = crate::state::profile::span("context_bindings");
        let supplied_visible = visible.is_some();
        let mut visible = if let Some(visible) = visible {
            visible
        } else if semantic {
            super::simulation_bindings::semantic_visible_cards(
                &view,
                super::simulation_bindings::arrival(engine, &projection),
            )?
        } else {
            super::simulation_bindings::visible_cards(
                &view,
                super::simulation_bindings::arrival(engine, &projection),
            )?
        };
        if semantic && !supplied_visible {
            visible.extend(super::super::projection::unlisted_public_zone_handles(
                engine,
                &mut projection,
                view.viewer,
            ));
        }
        for visible in visible {
            let object = projection
                .resolve(visible)
                .ok_or(SimulationError::InvalidAction)?;
            if let std::collections::btree_map::Entry::Vacant(entry) = handles.entry(object) {
                next = next.checked_add(1).ok_or(SimulationError::InvalidAction)?;
                let handle = AnalysisHandle(next);
                bindings.insert(handle, object);
                entry.insert(handle);
            }
        }
        drop(span_bindings);
        let lethal = {
            let _span = crate::state::profile::span("context_lethal_damage");
            lethal_damage(engine, &view, &projection)
        };
        let classes = {
            let _span = crate::state::profile::span("context_classes");
            permanent_classes(engine, &view, &projection, &bindings)
        };
        let trigger_classes = trigger_classes(engine, &view, &handles, &classes);
        let effect_bindings = payment_effect_bindings(engine, &view)?;
        Ok(Self {
            special_mana: special_mana(engine, &view),
            payment_costs_satisfied: engine.payment_additional_costs_satisfied(view.viewer),
            phyrexian_payment: super::simulation_phyrexian_payment::selection(
                engine,
                view.viewer,
                &handles,
                &effect_bindings,
            )?,
            combat_damage_amounts: combat_damage_amounts(engine, &view, &projection),
            lethal_damage: lethal,
            trigger_classes,
            chosen_cards: chosen_cards(engine),
            tested_selection: crate::game::resolution_evaluation::object_selection::tested_answers(
                engine,
                |object| handles.get(object).copied(),
            )
            .or_else(|| {
                crate::game::resolution_evaluation::players_selection::tested_answers(engine)
            }),
            target_outcomes: BTreeMap::new(),
            classes,
            text_word_changes: text_word_changes(engine, &view, &projection),
            view,
            projection,
            bindings,
            handles,
            effect_bindings,
        })
    }

    /// Bind semantic facts to the handles already issued by the player's
    /// presentation projection. A player view must not allocate a second
    /// live-object namespace for its search graph.
    pub(super) fn from_player_projection(
        engine: &MagicEngine,
        mut projection: ViewerProjection,
        view: MagicView,
    ) -> Result<Self, SimulationError> {
        let mut visible = super::simulation_bindings::semantic_visible_cards(
            &view,
            super::simulation_bindings::arrival(engine, &projection),
        )?;
        visible.extend(super::super::projection::unlisted_public_zone_handles(
            engine,
            &mut projection,
            view.viewer,
        ));
        let mut bindings = BTreeMap::new();
        for handle in &visible {
            let object = projection
                .resolve(*handle)
                .ok_or(SimulationError::InvalidAction)?;
            if bindings
                .insert(AnalysisHandle(*handle), object)
                .is_some_and(|old| old != object)
            {
                return Err(SimulationError::InvalidAction);
            }
        }
        Self::from_projected_with_domain(engine, &bindings, projection, view, true, Some(visible))
    }

    // The generic native session starts each recipient with only its permitted
    // root bindings. Invisible root labels must not influence new allocation.
    pub(super) fn semantic_seed(
        engine: &MagicEngine,
        roots: &BTreeMap<AnalysisHandle, ObjectId>,
        viewer: PlayerId,
    ) -> Result<(Self, u64), SimulationError> {
        let mut projection = ViewerProjection::for_search(viewer, 1);
        let view = engine.project_with(&mut projection);
        super::super::projection::unlisted_public_zone_handles(engine, &mut projection, viewer);
        let roots = roots
            .iter()
            .filter(|(_, object)| projection.issued_handle(**object).is_some())
            .map(|(handle, object)| (*handle, *object))
            .collect();
        let context =
            Self::from_projected_with_domain(engine, &roots, projection, view, true, None)?;
        let next = context
            .bindings
            .keys()
            .map(|handle| handle.0)
            .max()
            .unwrap_or(0);
        Ok((context, next))
    }

    /// Carry only bindings whose production viewer identity survived. Allocation
    /// is monotonic even when the highest issued handle disappears. Never consult
    /// physical component/slot lineage to resurrect an expired binding.
    pub(super) fn refreshed(
        &self,
        engine: &MagicEngine,
        next: &mut u64,
    ) -> Result<Self, SimulationError> {
        let mut projection = self.projection.clone();
        let view = engine.project_with(&mut projection);
        let opaque = super::super::projection::unlisted_public_zone_handles(
            engine,
            &mut projection,
            view.viewer,
        );
        let mut bindings = self
            .bindings
            .iter()
            .filter(|(_, object)| {
                self.projection
                    .issued_handle(**object)
                    .is_some_and(|old| projection.issued_handle(**object) == Some(old))
            })
            .map(|(handle, object)| (*handle, *object))
            .collect::<BTreeMap<_, _>>();
        let mut handles = bindings
            .iter()
            .map(|(handle, object)| (*object, *handle))
            .collect::<BTreeMap<_, _>>();
        let mut visible = super::simulation_bindings::semantic_visible_cards(
            &view,
            super::simulation_bindings::arrival(engine, &projection),
        )?;
        visible.extend(opaque);
        for visible in visible {
            let object = projection
                .resolve(visible)
                .ok_or(SimulationError::InvalidAction)?;
            if let std::collections::btree_map::Entry::Vacant(entry) = handles.entry(object) {
                *next = next.checked_add(1).ok_or(SimulationError::InvalidAction)?;
                let handle = AnalysisHandle(*next);
                bindings.insert(handle, object);
                entry.insert(handle);
            }
        }
        let classes = permanent_classes(engine, &view, &projection, &bindings);
        Ok(Self {
            special_mana: special_mana(engine, &view),
            payment_costs_satisfied: engine.payment_additional_costs_satisfied(view.viewer),
            phyrexian_payment: super::simulation_phyrexian_payment::selection(
                engine,
                view.viewer,
                &handles,
                &payment_effect_bindings(engine, &view)?,
            )?,
            combat_damage_amounts: combat_damage_amounts(engine, &view, &projection),
            lethal_damage: lethal_damage(engine, &view, &projection),
            trigger_classes: trigger_classes(engine, &view, &handles, &classes),
            chosen_cards: chosen_cards(engine),
            tested_selection: crate::game::resolution_evaluation::object_selection::tested_answers(
                engine,
                |object| handles.get(object).copied(),
            )
            .or_else(|| {
                crate::game::resolution_evaluation::players_selection::tested_answers(engine)
            }),
            target_outcomes: BTreeMap::new(),
            classes,
            text_word_changes: text_word_changes(engine, &view, &projection),
            effect_bindings: payment_effect_bindings(engine, &view)?,
            view,
            projection,
            bindings,
            handles,
        })
    }

    #[inline]
    pub(super) fn handle_for_object(&self, object: ObjectId) -> Option<AnalysisHandle> {
        self.projection.issued_handle(object)?;
        self.handles.get(&object).copied()
    }

    pub fn handle(&self, visible: u64) -> Result<AnalysisHandle, SimulationError> {
        let object = self
            .projection
            .resolve(visible)
            .ok_or(SimulationError::InvalidAction)?;
        self.handles
            .get(&object)
            .copied()
            .ok_or(SimulationError::InvalidAction)
    }

    pub(super) fn object(&self, handle: AnalysisHandle) -> Result<ObjectId, SimulationError> {
        let object = self
            .bindings
            .get(&handle)
            .copied()
            .ok_or(SimulationError::InvalidAction)?;
        // A retained root token alone is not authority after concealment/removal.
        if self.projection.issued_handle(object).is_none() {
            return Err(SimulationError::InvalidAction);
        }
        Ok(object)
    }

    pub(super) fn bound_object(&self, object: ObjectId) -> Result<AnalysisHandle, SimulationError> {
        let visible = self
            .projection
            .issued_handle(object)
            .ok_or(SimulationError::IncompleteKnowledge)?;
        self.handle(visible)
    }

    pub(super) fn effect(&self, handle: SemanticEffectHandle) -> Result<EffectId, SimulationError> {
        self.effect_bindings
            .get(&handle)
            .copied()
            .ok_or(SimulationError::InvalidAction)
    }

    pub(super) fn bound_effect(
        &self,
        effect: EffectId,
    ) -> Result<SemanticEffectHandle, SimulationError> {
        self.effect_bindings
            .iter()
            .find_map(|(handle, candidate)| (*candidate == effect).then_some(*handle))
            .ok_or(SimulationError::InvalidAction)
    }

    /// Publish the already projected UI facts with the graph's effect names.
    /// The production effect ID is needed while building the graph but must not
    /// leave the match player or become a second client-side identity.
    pub(super) fn into_player_view(
        mut self,
    ) -> Result<(MagicView, ViewerProjection), SimulationError> {
        let handles = self
            .effect_bindings
            .iter()
            .map(|(handle, effect)| (*effect, *handle))
            .collect::<BTreeMap<_, _>>();
        for offer in &mut self.view.actions {
            if let Some(effect) = offer.effect.take() {
                offer.effect_handle =
                    Some(*handles.get(&effect).ok_or(SimulationError::InvalidAction)?);
            }
        }
        if let Some(payment) = &mut self.view.payment {
            for source in &mut payment.sources {
                match (source.source, source.special_source.take()) {
                    (Some(_), None) => {}
                    (None, Some(effect)) => {
                        source.effect_handle =
                            Some(*handles.get(&effect).ok_or(SimulationError::InvalidAction)?);
                    }
                    _ => return Err(SimulationError::InvalidAction),
                }
            }
        }
        Ok((self.view, self.projection))
    }
}

fn payment_effect_bindings(
    engine: &MagicEngine,
    view: &MagicView,
) -> Result<BTreeMap<SemanticEffectHandle, EffectId>, SimulationError> {
    let offered = view
        .payment
        .iter()
        .flat_map(|payment| &payment.sources)
        .filter_map(|source| source.special_source)
        .chain(view.actions.iter().filter_map(|offer| offer.effect))
        .collect::<Vec<_>>();
    if offered.is_empty() {
        return Ok(BTreeMap::new());
    }
    let handles = super::semantic_references::effect_handles(engine)?;
    offered
        .into_iter()
        .map(|effect| {
            handles
                .get(&effect)
                .copied()
                .map(|handle| (handle, effect))
                .ok_or(SimulationError::IncompleteKnowledge)
        })
        .collect()
}

fn special_mana(engine: &MagicEngine, view: &MagicView) -> BTreeSet<EffectId> {
    view.actions
        .iter()
        .filter_map(|offer| offer.effect)
        .filter(|effect| crate::game::life_paid_mana::permission(engine, *effect).is_some())
        .collect()
}

/// Lethal damage for every object a combat damage offer names. Other views
/// need none, so this reads the engine only during combat damage.
fn lethal_damage(
    engine: &MagicEngine,
    view: &MagicView,
    projection: &ViewerProjection,
) -> BTreeMap<u64, i64> {
    view.actions
        .iter()
        .filter(|offer| offer.kind == VisibleActionKind::AssignCombatDamage)
        .flat_map(|offer| &offer.object_candidates)
        .filter_map(|visible| {
            let object = projection.resolve(*visible)?;
            Some((*visible, engine.lethal_damage(object).ok()?.get()))
        })
        .collect()
}

/// Assignment totals come from the same rules query that validates the issued action.
fn combat_damage_amounts(
    engine: &MagicEngine,
    view: &MagicView,
    projection: &ViewerProjection,
) -> BTreeMap<u64, i64> {
    view.actions
        .iter()
        .filter(|offer| offer.kind == VisibleActionKind::AssignCombatDamage)
        .filter_map(|offer| {
            let visible = offer.source?;
            let object = projection.resolve(visible)?;
            Some((
                visible,
                engine.combat_damage_assignment_amount(object).ok()?.get(),
            ))
        })
        .collect()
}

/// The substitutions of an open text-word choice that change its target.
fn text_word_changes(
    engine: &MagicEngine,
    view: &MagicView,
    projection: &ViewerProjection,
) -> Option<Vec<crate::state::TextWordSubstitution>> {
    let request = view.text_word.as_ref()?;
    let target = projection.resolve(request.target)?;
    let domain = request
        .bounded_values(crate::MAX_ENUMERATED_DECISION_CHOICES)
        .ok()?;
    Some(
        domain
            .choices
            .into_iter()
            .filter(|substitution| crate::game::text_words::changes(engine, target, *substitution))
            .collect(),
    )
}

pub(super) fn legal_actions(
    position: &HypotheticalPosition,
    limit: usize,
) -> Result<SimulationActions, SimulationError> {
    let _span = crate::state::profile::span("legal_actions");
    if !crate::state::verifying_memos()
        && let Some(direct) =
            super::direct_step_actions::try_enumerate_step_actions_direct(position, limit)
    {
        return Ok(direct);
    }
    let direct_check = if crate::state::verifying_memos() {
        super::direct_step_actions::try_enumerate_step_actions_direct(position, limit)
    } else {
        None
    };
    let player = position.actor();
    let context = Context::new(position, player)?;
    let _span = crate::state::profile::span("legal_actions_from_context");
    let mut actions = context_actions(&context, player, limit)?;
    // A null world: the player casts nothing from hand.
    if position.inert_hand == Some(player) {
        actions.actions.retain(|action| match action.kind {
            SimulationActionKind::Cast(handle) => context.object(handle).is_ok_and(|object| {
                !position.engine.object_in_player_region(
                    object,
                    crate::state::ZoneKind::Hand,
                    player,
                )
            }),
            SimulationActionKind::PlayBackFace(handle) => {
                context.object(handle).is_ok_and(|object| {
                    !position.engine.object_in_player_region(
                        object,
                        crate::state::ZoneKind::Hand,
                        player,
                    ) || position
                        .engine
                        .card_definition(object)
                        .and_then(|definition| position.engine.pack.modal_back_face(definition))
                        .is_some_and(|face| position.engine.pack.is_land_face(face))
                })
            }
            _ => true,
        });
    }
    if let Some(direct) = direct_check {
        if position.direct_handles {
            assert_eq!(
                direct.actions.len(),
                actions.actions.len(),
                "direct step legal_actions count disagreed with Context projection"
            );
        } else {
            assert_eq!(
                direct.actions, actions.actions,
                "direct step legal_actions disagreed with Context projection"
            );
        }
        assert_eq!(
            (direct.complete, direct.enumeration_complete),
            (actions.complete, actions.enumeration_complete),
            "direct step legal_actions completeness disagreed with Context projection"
        );
    }
    Ok(actions)
}

pub(super) fn context_actions(
    context: &Context,
    player: PlayerId,
    limit: usize,
) -> Result<SimulationActions, SimulationError> {
    if limit > MAX_SIMULATION_ACTIONS {
        return Err(SimulationError::InvalidAction);
    }
    if context.view.terminal.is_some() {
        return Ok(SimulationActions {
            actions: Vec::new(),
            complete: true,
            enumeration_complete: true,
        });
    }
    let mut kinds = Vec::new();
    let mut enumeration_complete = true;
    let mut omitted_conveniences = false;
    if let Some(payment) = &context.view.payment {
        if payment.authority != player {
            return Err(SimulationError::InvalidAction);
        }
        // Canonical contribution plans are bounded; do not certify the full
        // resource-order domain while another player is choosing assistance.
        enumeration_complete &= payment.assist_maximum.is_none();
        assist_payment::append(context, &mut kinds);
        if payment.alternative_life_cost.is_some() {
            kinds.push(SimulationActionKind::PayAlternativeLife);
        }
        for selection in &context.phyrexian_payment {
            kinds.push(SimulationActionKind::Pay(selection.clone()));
        }
        if payment.auto_pay_available {
            // Production AutoPay uses local object identity to break equivalent
            // plan ties. Independent worlds expose only portable manual choices.
            omitted_conveniences = true;
        }
        for source in &payment.sources {
            match (source.source, source.special_source) {
                (Some(source_handle), None) => {
                    let handle = context.handle(source_handle)?;
                    let sacrifice = source
                        .sacrifice
                        .map(|object| context.handle(object))
                        .transpose()?;
                    let counters_removed = source.counter_quote(&payment.remaining);
                    enumeration_complete &= source.counter_payment_limit.unwrap_or(0) == 0;
                    enumeration_complete &= super::simulation_triggered_mana::append_choices(
                        context,
                        &source.triggered_mana_options,
                        limit,
                        |accepted| {
                            kinds.push(SimulationActionKind::PaySource {
                                source: handle,
                                ordinal: source.ability_ordinal,
                                mana: source.mana_kind,
                                counters_removed,
                                sacrifice,
                                accepted,
                            });
                        },
                    )?;
                }
                (None, Some(effect)) => {
                    kinds.push(SimulationActionKind::PaySpecial(
                        context.bound_effect(effect)?,
                    ));
                }
                _ => return Err(SimulationError::InvalidAction),
            }
        }
        for offer in &payment.sacrifices {
            let object = context.handle(offer.object)?;
            kinds.push(match offer.counter {
                Some(kind) => {
                    SimulationActionKind::RemoveCounterForPayment(super::SemanticCounterOffer {
                        object,
                        kind,
                    })
                }
                None => SimulationActionKind::SacrificeForPayment(object),
            });
        }
        for offer in &payment.floating {
            kinds.push(SimulationActionKind::SpendFloating(offer.unit));
        }
        // An additional cost, such as Atog's sacrifice, must be paid before
        // the payment can commit even when no mana remains.
        if payment.remaining.is_empty() && context.payment_costs_satisfied != Some(false) {
            kinds.push(SimulationActionKind::CommitPayment);
        }
        if payment.teamwork_available.is_available() {
            kinds.push(SimulationActionKind::Teamwork);
        }
        if payment.bargain_available.is_available() {
            kinds.push(SimulationActionKind::Bargain);
        }
        if payment.kicker_available {
            kinds.push(SimulationActionKind::Kick);
        }
        if payment.second_kicker_available {
            kinds.push(SimulationActionKind::KickSecond);
        }
        kinds.extend(
            payment
                .replicate_available
                .iter()
                .copied()
                .map(SimulationActionKind::Replicate),
        );
        if payment.buyback_available.is_available() {
            kinds.push(SimulationActionKind::Buyback);
        }
        if payment.cancelable {
            kinds.push(SimulationActionKind::CancelPayment);
        }
    } else if let Some(complete) =
        super::simulation_prompt_actions::answers(context, player, limit, &mut kinds)?
    {
        enumeration_complete &= complete;
    } else if let Some(choice) = &context.view.object_group {
        if choice.authority != player {
            return Err(SimulationError::UnsupportedProfile);
        }
        let mut cards = choice
            .candidates
            .iter()
            .map(|handle| context.handle(*handle))
            .collect::<Result<Vec<_>, _>>()?;
        cards.sort();
        if choice.cancelable {
            kinds.push(SimulationActionKind::CancelChoice);
        }
        let exact_sacrifice_or_damage =
            choice.cancelable && choice.kind == crate::ObjectGroupChoiceKind::SacrificePermanents;
        let maximum = choice.maximum as usize;
        let minimum = if exact_sacrifice_or_damage {
            maximum
        } else {
            choice.minimum as usize
        };
        if exact_sacrifice_or_damage && maximum > 0 {
            kinds.push(SimulationActionKind::SelectCards(Vec::new()));
        }
        let selection_limit = limit.saturating_sub(kinds.len()).saturating_add(1);
        enumeration_complete &= if let Some(answers) = &context.tested_selection {
            // A condition on the whole answer: a few legal answers, and not
            // every subset.
            for answer in answers {
                let mut cards = answer
                    .iter()
                    .map(|object| context.bound_object(*object))
                    .collect::<Result<Vec<_>, _>>()?;
                cards.sort();
                kinds.push(SimulationActionKind::SelectCards(cards));
            }
            false
        } else if choice.ordered {
            super::simulation_choice_actions::ordered(
                &cards,
                minimum,
                maximum,
                selection_limit,
                |cards| kinds.push(SimulationActionKind::SelectCards(cards)),
            )
        } else {
            super::simulation_combat_actions::card_subsets(
                &cards,
                minimum,
                maximum,
                selection_limit,
                |cards| kinds.push(SimulationActionKind::SelectCards(cards)),
            )
        };
    } else {
        for offer in &context.view.actions {
            let source = || context.handle(offer.source.ok_or(SimulationError::InvalidAction)?);
            match offer.kind {
                VisibleActionKind::PlayFirst => {
                    kinds.push(SimulationActionKind::ChooseStartingPlayer { on_play: true });
                }
                VisibleActionKind::DrawFirst => {
                    kinds.push(SimulationActionKind::ChooseStartingPlayer { on_play: false });
                }
                VisibleActionKind::KeepOpeningHand => kinds.push(SimulationActionKind::Keep),
                VisibleActionKind::Mulligan => kinds.push(SimulationActionKind::Mulligan),
                VisibleActionKind::PlayLand => {
                    kinds.push(SimulationActionKind::PlayLand(source()?));
                }
                VisibleActionKind::PlayBackFace => {
                    kinds.push(SimulationActionKind::PlayBackFace(source()?));
                }
                VisibleActionKind::CastSpell => kinds.push(SimulationActionKind::Cast(source()?)),
                VisibleActionKind::ActivateManaAbility => {
                    enumeration_complete &= super::simulation_triggered_mana::enumerate(
                        context, offer, limit, &mut kinds,
                    )?;
                }
                VisibleActionKind::ActivateAbility => {
                    kinds.push(SimulationActionKind::ActivateAbility {
                        source: source()?,
                        ordinal: offer
                            .ability_ordinal
                            .ok_or(SimulationError::InvalidAction)?,
                    });
                }
                VisibleActionKind::PassPriority => kinds.push(SimulationActionKind::Pass),
                VisibleActionKind::DeclareAttackers
                | VisibleActionKind::DeclareBlockers
                | VisibleActionKind::AssignCombatDamage => {
                    enumeration_complete &= super::simulation_combat_actions::choices(
                        context,
                        offer,
                        limit.saturating_add(1),
                        &mut kinds,
                    )?;
                }
                VisibleActionKind::Concede => { /* Resignation is not a game-theoretic move. */ }
                VisibleActionKind::TakeSpecialAction => {
                    // Life-paid mana executes as an ordinary action. Other
                    // special actions still mark enumeration incomplete.
                    let effect = offer.effect.ok_or(SimulationError::InvalidAction)?;
                    if context.special_mana.contains(&effect) {
                        kinds.push(SimulationActionKind::ActivateSpecialMana(
                            context.bound_effect(effect)?,
                        ));
                    } else {
                        enumeration_complete = false;
                    }
                }
            }
        }
    }
    if kinds.iter().any(|kind| {
        matches!(
            kind,
            SimulationActionKind::Attack { .. }
                | SimulationActionKind::Block(_)
                | SimulationActionKind::SelectCards(_)
        )
    }) {
        // Keep the bounded enumerator's extrema-first prefix. Re-sorting would
        // discard all-attack/full-block choices after the first few subsets.
        let mut seen = std::collections::BTreeSet::new();
        kinds.retain(|kind| seen.insert(kind.clone()));
    } else {
        kinds.sort();
        kinds.dedup();
    }
    enumeration_complete &= kinds.len() <= limit;
    kinds.truncate(limit);
    Ok(SimulationActions {
        actions: kinds
            .into_iter()
            .map(|kind| SimulationAction { player, kind })
            .collect(),
        complete: enumeration_complete && !omitted_conveniences,
        enumeration_complete,
    })
}

pub(super) fn command(
    position: &HypotheticalPosition,
    action: &SimulationAction,
) -> Result<MagicCommand, SimulationError> {
    let context = Context::new(position, action.player)?;
    context_command(&context, action)
}

/// Fast command construction for multi-step `advance_decision` when
/// `position` is in flight at the same state revision as `root_ctx` (so
/// all battlefield/hand/stack `AnalysisHandle -> ObjectId` bindings in
/// `root_ctx` remain valid without re-projecting `MagicView`).
pub(super) fn fast_in_flight_command(
    position: &HypotheticalPosition,
    root_ctx: &Context,
    action: &SimulationAction,
) -> Option<Result<MagicCommand, SimulationError>> {
    use crate::game::in_flight::InFlightStage;
    let in_flight = position.engine.in_flight.as_ref()?;
    if position
        .engine
        .decision_authority(in_flight.decision_player)
        != Some(action.player)
    {
        return None;
    }
    match &action.kind {
        SimulationActionKind::ChooseTarget(target) => {
            let InFlightStage::Targets { groups, .. } = &in_flight.stage else {
                return None;
            };
            let [group] = groups.as_slice() else {
                return None;
            };
            let resolved = match target {
                SimulationTarget::Player(player) => crate::Target::Player(*player),
                SimulationTarget::Card(handle) => match root_ctx.object(*handle) {
                    Ok(object) => crate::Target::Object(object),
                    Err(err) => return Some(Err(err)),
                },
            };
            Some(Ok(MagicCommand::ChooseTargets {
                decision_id: in_flight.decision,
                decision_revision: in_flight.decision_revision,
                groups: vec![crate::TargetSelection {
                    group_id: group.id,
                    targets: vec![resolved],
                    divisions: Vec::new(),
                }],
            }))
        }
        SimulationActionKind::Pay(selection)
            if selection.assist_player.is_none()
                && selection.assist_amount.is_none()
                && selection.special_sources.is_empty()
                && selection.triggered_mana.is_empty()
                && selection.sacrifices.is_empty()
                && selection.counters.is_empty() =>
        {
            let InFlightStage::Payment(_) = &in_flight.stage else {
                return None;
            };
            let mut sources = Vec::with_capacity(selection.sources.len());
            for source in &selection.sources {
                let object = match root_ctx.object(source.source) {
                    Ok(object) => object,
                    Err(err) => return Some(Err(err)),
                };
                let sacrifice = match source.sacrifice {
                    Some(handle) => match root_ctx.object(handle) {
                        Ok(object) => Some(object),
                        Err(err) => return Some(Err(err)),
                    },
                    None => None,
                };
                sources.push(crate::ManaAbilityActivation {
                    source: object,
                    ability_ordinal: source.ordinal,
                    mana_kind: source.mana,
                    sacrifice,
                    counters_removed: source.counters_removed,
                });
            }
            Some(Ok(MagicCommand::ChoosePayment {
                decision_id: in_flight.decision,
                decision_revision: in_flight.decision_revision,
                choice: ManaPaymentChoice::Pay(crate::PaymentSelection {
                    triggered_mana: BTreeMap::new(),
                    phyrexian_life: selection.phyrexian_life,
                    sources,
                    special_sources: Vec::new(),
                    floating: selection.floating.clone(),
                    floating_assignments: selection.floating_assignments.clone(),
                    sacrifices: Vec::new(),
                    counters: Vec::new(),
                }),
            }))
        }
        _ => None,
    }
}

/// Computes permanent equivalence classes for `context` on demand (used by
/// lazy analytical target enumeration when `context.classes` was skipped at
/// a priority window).
pub(super) fn permanent_classes_for_context(
    engine: &MagicEngine,
    context: &Context,
) -> BTreeMap<AnalysisHandle, Hash256> {
    if !context.classes.is_empty() {
        return context.classes.clone();
    }
    permanent_classes_inner(
        engine,
        &context.view,
        &context.projection,
        &context.bindings,
        None,
    )
}

fn single_target_command(
    context: &Context,
    target: &SimulationTarget,
) -> Result<MagicCommand, SimulationError> {
    let choice = context
        .view
        .decision
        .as_ref()
        .ok_or(SimulationError::InvalidAction)?;
    let [group] = choice.groups.as_slice() else {
        return Err(SimulationError::InvalidAction);
    };
    Ok(MagicCommand::ChooseTargets {
        decision_id: choice.id,
        decision_revision: choice.revision,
        groups: vec![crate::TargetSelection {
            group_id: group.id,
            targets: vec![match target {
                SimulationTarget::Player(player) => crate::Target::Player(*player),
                SimulationTarget::Card(handle) => crate::Target::Object(context.object(*handle)?),
            }],
            divisions: Vec::new(),
        }],
    })
}

pub(super) fn context_command(
    context: &Context,
    action: &SimulationAction,
) -> Result<MagicCommand, SimulationError> {
    if let Some(command) = super::simulation_prompt_actions::command(context, action)? {
        return Ok(command);
    }
    let object = |handle| context.object(handle);
    Ok(match &action.kind {
        SimulationActionKind::ChooseStartingPlayer { on_play } => {
            MagicCommand::ChooseStartingPlayer { on_play: *on_play }
        }
        SimulationActionKind::Keep => MagicCommand::KeepOpeningHand,
        SimulationActionKind::Mulligan => MagicCommand::Mulligan,
        SimulationActionKind::PlayLand(handle) => MagicCommand::PlayLand {
            object: object(*handle)?,
        },
        SimulationActionKind::Cast(handle) => MagicCommand::CastSpell {
            object: object(*handle)?,
        },
        SimulationActionKind::PlayBackFace(handle) => MagicCommand::PlayBackFace {
            object: object(*handle)?,
        },
        SimulationActionKind::Pass => MagicCommand::PassPriority,
        SimulationActionKind::ActivateAbility { source, ordinal } => {
            MagicCommand::ActivateAbility {
                activation: crate::AbilityActivation {
                    source: object(*source)?,
                    ability_ordinal: *ordinal,
                },
            }
        }
        SimulationActionKind::ChooseTarget(target) => single_target_command(context, target)?,
        SimulationActionKind::CancelTarget => {
            let choice = context
                .view
                .decision
                .as_ref()
                .ok_or(SimulationError::InvalidAction)?;
            MagicCommand::DecisionCancellation {
                decision_id: choice.id,
                decision_revision: choice.revision,
            }
        }
        SimulationActionKind::Attack {
            attacker_defenders,
            attackers,
            defender,
        } => MagicCommand::DeclareAttackers {
            attacker_defenders: super::attack_defenders::bind(attacker_defenders, object)?,
            attackers: attackers
                .iter()
                .map(|handle| object(*handle))
                .collect::<Result<_, _>>()?,
            defender: *defender,
            bands: Vec::new(),
        },
        SimulationActionKind::Block(blocks) => MagicCommand::DeclareBlockers {
            blocks: blocks
                .iter()
                .map(|(blocker, attacker)| {
                    Ok(BlockAssignment {
                        blocker: object(*blocker)?,
                        attacker: object(*attacker)?,
                    })
                })
                .collect::<Result<_, SimulationError>>()?,
        },
        SimulationActionKind::Damage(choices) => MagicCommand::AssignCombatDamage {
            assignments: choices
                .iter()
                .map(|choice| {
                    Ok(CombatDamageChoice {
                        source: object(choice.source)?,
                        recipient: match choice.target {
                            SimulationTarget::Card(handle) => {
                                CombatDamageTarget::Object(object(handle)?)
                            }
                            SimulationTarget::Player(player) => CombatDamageTarget::Player(player),
                        },
                        amount: choice.amount,
                    })
                })
                .collect::<Result<_, SimulationError>>()?,
        },
        SimulationActionKind::SelectCards(cards) => {
            let choice = context
                .view
                .object_group
                .as_ref()
                .ok_or(SimulationError::InvalidAction)?;
            MagicCommand::ChooseObjectGroup {
                decision_id: choice.id,
                decision_revision: choice.revision,
                objects: cards
                    .iter()
                    .map(|handle| object(*handle))
                    .collect::<Result<_, _>>()?,
            }
        }
        SimulationActionKind::ActivateMana {
            source,
            ordinal,
            mana,
            accepted,
        } => super::simulation_triggered_mana::command(
            context,
            *source,
            *ordinal,
            *mana,
            accepted.as_deref(),
        )?,
        SimulationActionKind::ActivateSpecialMana(effect) => MagicCommand::TakeSpecialAction {
            effect: context.effect(*effect)?,
        },
        // Prompt answers were mapped above; reaching here means their
        // prompt is not open.
        SimulationActionKind::ChooseTargets(_)
        | SimulationActionKind::ChooseDiscardPlacement(_)
        | SimulationActionKind::ChooseVariables(_)
        | SimulationActionKind::ChooseModes(_)
        | SimulationActionKind::ChooseProliferate { .. }
        | SimulationActionKind::ChooseObject(_)
        | SimulationActionKind::ChooseComponent(_)
        | SimulationActionKind::ChooseManaAbility { .. }
        | SimulationActionKind::SacrificeForPayment(_)
        | SimulationActionKind::RemoveCounterForPayment(_)
        | SimulationActionKind::PaySource { .. }
        | SimulationActionKind::PaySpecial(_)
        | SimulationActionKind::SpendFloating(_)
        | SimulationActionKind::ChooseTappedState { .. }
        | SimulationActionKind::ChooseVenture(_)
        | SimulationActionKind::ChooseBasicLandType(_)
        | SimulationActionKind::ChooseBoolean(_)
        | SimulationActionKind::ChooseScalar(_)
        | SimulationActionKind::ChooseTextWord { .. }
        | SimulationActionKind::ChooseDamageInterception(_)
        | SimulationActionKind::ChooseReplacement(_)
        | SimulationActionKind::OrderTriggers(_)
        | SimulationActionKind::CancelChoice => return Err(SimulationError::InvalidAction),
        SimulationActionKind::CommitPayment
        | SimulationActionKind::CancelPayment
        | SimulationActionKind::PayAlternativeLife
        | SimulationActionKind::Teamwork
        | SimulationActionKind::Bargain
        | SimulationActionKind::Kick
        | SimulationActionKind::KickSecond
        | SimulationActionKind::Replicate(_)
        | SimulationActionKind::Buyback
        | SimulationActionKind::Splice { .. }
        | SimulationActionKind::Pay(_) => {
            let payment = context
                .view
                .payment
                .as_ref()
                .ok_or(SimulationError::InvalidAction)?;
            let choice = match &action.kind {
                SimulationActionKind::Pay(selection) => assist_payment::choice(context, selection)?,
                SimulationActionKind::Splice { source, ordinal } => ManaPaymentChoice::Splice {
                    source: object(*source)?,
                    ability_ordinal: *ordinal,
                },
                SimulationActionKind::Teamwork => {
                    if !payment.teamwork_available.is_available() {
                        return Err(SimulationError::InvalidAction);
                    }
                    ManaPaymentChoice::Teamwork
                }
                SimulationActionKind::Bargain => {
                    if !payment.bargain_available.is_available() {
                        return Err(SimulationError::InvalidAction);
                    }
                    ManaPaymentChoice::Bargain
                }
                SimulationActionKind::KickSecond => {
                    if !payment.second_kicker_available {
                        return Err(SimulationError::InvalidAction);
                    }
                    ManaPaymentChoice::KickSecond
                }
                SimulationActionKind::Kick => {
                    if !payment.kicker_available {
                        return Err(SimulationError::InvalidAction);
                    }
                    ManaPaymentChoice::Kick
                }
                SimulationActionKind::Replicate(ability) => {
                    if !payment.replicate_available.contains(ability) {
                        return Err(SimulationError::InvalidAction);
                    }
                    ManaPaymentChoice::Replicate { ability: *ability }
                }
                SimulationActionKind::Buyback => {
                    if !payment.buyback_available.is_available() {
                        return Err(SimulationError::InvalidAction);
                    }
                    ManaPaymentChoice::Buyback
                }
                SimulationActionKind::CancelPayment => ManaPaymentChoice::Cancel,
                SimulationActionKind::PayAlternativeLife => {
                    if payment.alternative_life_cost.is_none() {
                        return Err(SimulationError::InvalidAction);
                    }
                    ManaPaymentChoice::PayLife
                }
                _ => ManaPaymentChoice::Pay(crate::PaymentSelection::default()),
            };
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.revision,
                choice,
            }
        }
    })
}

pub(super) fn information_key(position: &HypotheticalPosition, viewer: PlayerId) -> Hash256 {
    super::simulation_hash::information_key(position, viewer)
}

/// The class of each bound permanent the rules cannot tell from another:
/// what it is, who owns it, how long it has been controlled, and what
/// applies to it, by content. A permanent something names is a class of
/// its own.
fn permanent_classes(
    engine: &MagicEngine,
    view: &MagicView,
    projection: &ViewerProjection,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
) -> BTreeMap<AnalysisHandle, Hash256> {
    // Only a combat declaration, a choice of one object and a choice of
    // targets read classes; most positions offer none, and the classes cost
    // as much as the projection on a wide board.
    let declares = view.actions.iter().any(|offer| {
        matches!(
            offer.kind,
            VisibleActionKind::DeclareAttackers | VisibleActionKind::DeclareBlockers
        )
    });
    let chooses = view
        .object_choice
        .as_ref()
        .is_some_and(|choice| choice.candidates.len() > 1)
        || view
            .trigger_order
            .as_ref()
            .is_some_and(|order| order.candidates.len() > 1)
        || view.decision.as_ref().is_some_and(|decision| {
            decision
                .groups
                .iter()
                .any(|group| group.candidates.len() > 1)
        });
    if !declares && !chooses {
        return BTreeMap::new();
    }
    if declares && !chooses {
        // Combat declaration only queries classes of attacker/blocker
        // candidates and current attackers; skip non-combat permanents (lands,
        // enchantments, uninvolved creatures).
        let mut only = BTreeSet::new();
        for offer in &view.actions {
            if matches!(
                offer.kind,
                VisibleActionKind::DeclareAttackers | VisibleActionKind::DeclareBlockers
            ) {
                for &handle in &offer.object_candidates {
                    if let Some(object) = projection.resolve(handle) {
                        only.insert(object);
                    }
                }
                if let Some(preview) = &offer.preview {
                    for attack in &preview.attacks {
                        if let Some(object) = projection.resolve(attack.attacker) {
                            only.insert(object);
                        }
                    }
                    for block in &preview.blocks {
                        if let Some(object) = projection.resolve(block.blocker) {
                            only.insert(object);
                        }
                        for group in &block.groups {
                            if let Some(object) = projection.resolve(group.attacker) {
                                only.insert(object);
                            }
                            for &member in &group.members {
                                if let Some(object) = projection.resolve(member) {
                                    only.insert(object);
                                }
                            }
                        }
                    }
                }
            }
        }
        if let Some(combat) = &view.combat {
            for attacker in &combat.attackers {
                if let Some(object) = projection.resolve(attacker.attacker) {
                    only.insert(object);
                }
            }
        }
        return permanent_classes_inner(engine, view, projection, bindings, Some(&only));
    }
    permanent_classes_inner(engine, view, projection, bindings, None)
}

fn permanent_classes_inner(
    engine: &MagicEngine,
    view: &MagicView,
    projection: &ViewerProjection,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    only: Option<&BTreeSet<ObjectId>>,
) -> BTreeMap<AnalysisHandle, Hash256> {
    use crate::state::{ObjectRole, ZoneKind};
    // A permanent something names is a class of its own: what is attached
    // to it, a spell or ability on the stack that it is the source or a
    // target of, and the ability being announced from it. Another copy is
    // not named by them, so choosing it is another choice.
    let mut named = view
        .permanent_details
        .iter()
        .filter(|detail| !detail.attachments.is_empty())
        .filter_map(|detail| projection.resolve(detail.handle))
        .collect::<std::collections::BTreeSet<_>>();
    for item in &view.stack {
        let targets = item.targets.iter().filter_map(|target| match target {
            crate::VisibleTarget::Handle(handle) => Some(*handle),
            crate::VisibleTarget::Player(_) | crate::VisibleTarget::Team(_) => None,
        });
        named.extend(
            item.source
                .into_iter()
                .chain(targets)
                .filter_map(|handle| projection.resolve(handle)),
        );
    }
    if let Some(cursor) = &engine.in_flight
        && let crate::game::in_flight::InFlightSubject::ActivatedAbility(activation) =
            cursor.subject
    {
        named.insert(activation.source);
    }
    let query = engine.rules_query();
    let mut characteristics_query = engine.characteristic_query();
    let battlefield = query.location(ZoneKind::Battlefield, None);
    let mut classes = BTreeMap::new();
    for (handle, object) in bindings {
        if only.is_some_and(|set| !set.contains(object)) {
            continue;
        }
        let Some(state) = query.object(*object) else {
            continue;
        };
        if state.location != battlefield {
            continue;
        }
        let ObjectRole::Permanent(permanent) = &state.role else {
            continue;
        };
        let (Ok(characteristics), Ok(effects)) = (
            characteristics_query.derive_shared(*object),
            engine
                .state
                .characteristic_effect_candidates(state.game, *object),
        ) else {
            continue;
        };
        let mut hash = ClassHasher::new();
        hash.u64(
            engine
                .card_definition(*object)
                .map_or(u64::MAX, |definition| u64::from(definition.index())),
        );
        hash_characteristics(&mut hash, &characteristics);
        hash.bool(permanent.tapped);
        hash.bool(permanent.phased_out);
        // Who gets it back when it leaves, and whether it could attack or
        // tap: a choice of which permanent to keep reads both.
        hash.u64(
            engine
                .owner(*object)
                .map_or(u64::MAX, |player| u64::from(player.0)),
        );
        hash.bool(characteristics.controller.is_some_and(|controller| {
            engine.continuously_controlled_since_controllers_turn(*object, controller)
        }));
        hash.bool(
            characteristics
                .controller
                .is_some_and(|controller| engine.symbol_costs_ready(*object, controller, None)),
        );
        hash.i64(permanent.damage.marked.get());
        hash.bool(!permanent.damage.deathtouch_sources.is_empty());
        match permanent.last_declared_attacker_turn {
            Some(turn) => {
                hash.bool(true);
                hash.u64(turn.0);
            }
            None => hash.bool(false),
        }
        hash.u64(state.counters.len() as u64);
        for (kind, amount) in &state.counters {
            hash.u32(kind.0);
            hash.i64(amount.get());
        }
        hash.u64(state.designations.len() as u64);
        for designation in &state.designations {
            if engine.characteristic_rules.history_only(designation.kind) {
                hash.u32(designation.kind.0);
                hash.u32(u32::from(designation.slot));
                hash.bytes(
                    format!("{:?}|{:?}", designation.duration, designation.value).as_bytes(),
                );
            } else {
                hash.bytes(format!("{designation:?}").as_bytes());
            }
        }
        let commanders = crate::state::commander::commanders(&engine.state, *object);
        hash.u64(commanders.len() as u64);
        for player in commanders {
            hash.u32(player.0);
        }
        hash.u64(effects.len() as u64);
        for (effect, part) in &effects {
            hash.u64((u64::from(effect.slot) << 32) | u64::from(effect.generation));
            hash.u64(*part as u64);
        }
        if named.contains(object) {
            hash.u64(u64::from(object.slot));
            hash.u64(u64::from(object.generation));
        }
        classes.insert(*handle, hash.finish());
    }
    classes
}

/// The cards a choice of one object at a time has chosen so far.
fn chosen_cards(engine: &MagicEngine) -> Vec<(vizier_content_magic::CardDefId, PlayerId)> {
    let Some(crate::game::in_flight::InFlightStage::ObjectChoice { chosen, .. }) =
        engine.in_flight.as_ref().map(|cursor| &cursor.stage)
    else {
        return Vec::new();
    };
    chosen
        .iter()
        .filter_map(|object| Some((engine.card_definition(*object)?, engine.owner(*object)?)))
        .collect()
}

/// The class of each candidate of an open trigger order; see
/// [`Context::trigger_classes`].
fn trigger_classes(
    engine: &MagicEngine,
    view: &MagicView,
    handles: &BTreeMap<ObjectId, AnalysisHandle>,
    classes: &BTreeMap<AnalysisHandle, Hash256>,
) -> Vec<Hash256> {
    let Some(request) = &view.trigger_order else {
        return Vec::new();
    };
    engine
        .rules_query()
        .active_flow()
        .pending_triggers
        .iter()
        .take(request.candidates.len())
        .map(|trigger| {
            let mut hash = ClassHasher::new();
            hash.bytes(format!("{:?}", trigger.placement).as_bytes());
            hash.u64(u64::from(trigger.controller.0));
            match &trigger.origin {
                crate::state::PendingTriggerOrigin::Card {
                    ability,
                    program,
                    source,
                } => {
                    hash.u64(1);
                    hash.u64(u64::from(ability.index()));
                    hash.u64(u64::from(program.index()));
                    let class = match source {
                        crate::state::ObjectReference::Live(object) => {
                            handles.get(object).and_then(|handle| classes.get(handle))
                        }
                        crate::state::ObjectReference::LastKnown(_) => None,
                    };
                    match class {
                        Some(class) => hash.bytes(&class.0),
                        None => hash.bytes(format!("{source:?}").as_bytes()),
                    }
                }
                crate::state::PendingTriggerOrigin::Inherent(kind) => {
                    hash.u64(2);
                    super::simulation_inherent::hash(*kind, |word| hash.u64(word));
                }
            }
            hash.bytes(format!("{:?}", trigger.captured).as_bytes());
            hash.finish()
        })
        .collect()
}

/// Two independently seeded `SipHash` streams: 128 bits that tell the
/// permanents of one board apart, and secure nothing.
struct ClassHasher([std::hash::DefaultHasher; 2]);

impl ClassHasher {
    fn new() -> Self {
        use std::hash::Hasher;
        Self(std::array::from_fn(|seed| {
            let mut stream = std::hash::DefaultHasher::new();
            stream.write_u64(0x9e37_79b9_7f4a_7c15 ^ seed as u64);
            stream
        }))
    }
    fn u64(&mut self, value: u64) {
        use std::hash::Hasher;
        for stream in &mut self.0 {
            stream.write_u64(value);
        }
    }
    fn u32(&mut self, value: u32) {
        self.u64(u64::from(value));
    }
    fn i64(&mut self, value: i64) {
        use std::hash::Hasher;
        for stream in &mut self.0 {
            stream.write_i64(value);
        }
    }
    fn bool(&mut self, value: bool) {
        self.u64(u64::from(value));
    }
    fn bytes(&mut self, value: &[u8]) {
        use std::hash::Hasher;
        for stream in &mut self.0 {
            stream.write_usize(value.len());
            stream.write(value);
        }
    }
    fn finish(&self) -> Hash256 {
        use std::hash::Hasher;
        let first = self.0[0].finish();
        let second = self.0[1].finish();
        let mut out = [0; 32];
        out[..8].copy_from_slice(&first.to_le_bytes());
        out[8..16].copy_from_slice(&second.to_le_bytes());
        out[16..24].copy_from_slice(&(first ^ second.rotate_left(29)).to_le_bytes());
        out[24..].copy_from_slice(&(second ^ first.rotate_left(13)).to_le_bytes());
        Hash256(out)
    }
}

/// Every field of the characteristics, as the values themselves rather than
/// their debug text.
fn hash_characteristics(
    hash: &mut ClassHasher,
    characteristics: &crate::state::CurrentCharacteristics,
) {
    hash.u32(characteristics.name.index());
    hash.bytes(format!("{:?}", characteristics.colors).as_bytes());
    hash.u64(characteristics.type_line.supertypes.len() as u64);
    for id in &characteristics.type_line.supertypes {
        hash.u32(id.index());
    }
    hash.u64(characteristics.type_line.card_types.len() as u64);
    for id in &characteristics.type_line.card_types {
        hash.u32(id.index());
    }
    hash.u64(characteristics.type_line.subtypes.len() as u64);
    for id in &characteristics.type_line.subtypes {
        hash.u32(id.index());
    }
    hash.u64(characteristics.abilities.len() as u64);
    for id in &characteristics.abilities {
        hash.u32(id.index());
    }
    hash.u64(characteristics.keywords.len() as u64);
    for id in &characteristics.keywords {
        hash.u32(id.index());
    }
    hash.u64(
        characteristics
            .controller
            .map_or(u64::MAX, |player| u64::from(player.0)),
    );
    for value in [
        characteristics.power,
        characteristics.toughness,
        characteristics.loyalty,
        characteristics.defense,
    ] {
        hash.bool(value.is_some());
        hash.i64(value.map_or(0, vizier_core::CheckedI64::get));
    }
    hash.bytes(format!("{:?}", characteristics.text_substitutions).as_bytes());
}
