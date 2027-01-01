//! An additive corpus path through production recipient export and dispatch.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{ComplianceError, Driver};
use prost::Message;
use std::collections::BTreeMap;
use std::sync::Arc;
use vizier_core::{ActorId, ClientCommandId, Hash256, ObjectId, PlayerId};
use vizier_magic::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic::{
    CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome, ManaPaymentChoice,
    PlayerView, PlayerViewFence, SemanticLocation, SemanticRegionHandle, ViewerProjection,
    VisibleActionKind,
};
use vizier_magic_wire::{
    decode_player_view, decode_recipient_action, encode_player_view, encode_recipient_action,
};

#[path = "execute_player_view_prospective.rs"]
mod prospective;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionPath {
    #[default]
    Native,
    PlayerView,
}

#[derive(Default)]
pub(super) struct Boundary {
    projections: BTreeMap<PlayerId, ViewerProjection>,
    root_order_audit: bool,
    observation: Option<CheckedObservation>,
}

struct CheckedObservation {
    position: PlayerViewFence,
    views: Arc<BTreeMap<PlayerId, PlayerView>>,
}

impl Boundary {
    pub(super) fn offered_cast_x(
        &mut self,
        engine: &MagicEngine,
        player: PlayerId,
        authority: PlayerId,
    ) -> Result<Option<i64>, ComplianceError> {
        if self.projections.is_empty() {
            return Ok(engine.pending_offered_cast_x(player));
        }
        let views = self.observe(engine)?;
        let view = views
            .get(&authority)
            .ok_or_else(|| ComplianceError::fault("PlayerView cast authority"))?;
        let graph = view.recipient().graph();
        let value = graph
            .pending_targets
            .as_ref()
            .filter(|pending| {
                pending.decision_player == player
                    && pending.purpose == vizier_magic::SemanticTargetChoicePurpose::Targets
            })
            .map(|pending| &pending.announcement)
            .or_else(|| {
                graph
                    .pending_payment
                    .as_ref()
                    .filter(|pending| pending.decision_player == player)
                    .map(|pending| &pending.announcement)
            })
            .and_then(|announcement| announcement.choices.as_ref())
            .filter(|choices| choices.offered.is_some())
            .and_then(|choices| choices.variables.iter().find(|(id, _)| id.0 == 0))
            .map(|(_, value)| value.get());
        Ok(value)
    }

    pub(super) fn new(
        path: ExecutionPath,
        engine: &MagicEngine,
        root_order_audit: bool,
    ) -> Result<Self, ComplianceError> {
        let mut boundary = Self {
            root_order_audit,
            ..Self::default()
        };
        if path == ExecutionPath::PlayerView {
            for player in engine.players() {
                boundary
                    .projections
                    .insert(player, ViewerProjection::for_player_view(player, 1));
            }
            boundary.observe(engine)?;
        }
        Ok(boundary)
    }

    fn take_issued_position(&mut self) -> Result<PlayerViewFence, ComplianceError> {
        self.observation
            .take()
            .map(|checked| checked.position)
            .ok_or_else(|| ComplianceError::fault("missing issued PlayerView position"))
    }

    fn observe(
        &mut self,
        engine: &MagicEngine,
    ) -> Result<Arc<BTreeMap<PlayerId, PlayerView>>, ComplianceError> {
        // The post-command observation is also the next command's starting
        // position. The engine's fence includes state and held choices, so
        // checking this position takes constant work as the journal grows.
        let position = engine.player_view_fence();
        if let Some(checked) = &self.observation
            && checked.position == position
        {
            return Ok(Arc::clone(&checked.views));
        }
        self.observation = None;
        let views = self.projections
            .iter_mut()
            .map(|(player, projection)| {
                let cursor = ObservationCursor::new(
                    StreamScope {
                        session: engine.match_id().0,
                        recipient: *player,
                        rules: engine.card_pack().ruleset().hash(),
                        content: engine.card_pack().canonical_hash(),
                        schema: CURSOR_SCHEMA,
                    },
                    Position {
                        sequence: 0,
                        digest: Hash256::ZERO,
                    },
                )
                .map_err(|error| ComplianceError::fault(format!("PlayerView cursor: {error:?}")))?;
                vizier_magic::fault_capture::arm();
                let exported = engine.player_view(projection, cursor, |player, kind| {
                    Some(SemanticLocation {
                        region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                        container: None,
                    })
                });
                let notes = vizier_magic::fault_capture::notes();
                vizier_magic::fault_capture::disarm();
                let view = exported.map_err(|error| {
                    let stage = engine.serialization_record().in_flight.map(|cursor| (cursor.subject, cursor.stage, cursor.object_group_selections));
                    ComplianceError::fault(format!(
                        "PlayerView export for player {} at revision {}: {error:?}; native stage: {stage:?}; context: {:?}",
                        player.0,
                        engine.state().revision().0,
                        notes.subject,
                    ))
                })?;
                let bytes = encode_player_view(&view).map_err(|error| {
                    ComplianceError::fault(format!("PlayerView encode: {error:?}"))
                })?;
                let decoded = decode_player_view(&bytes, engine.card_pack()).map_err(|error| {
                    ComplianceError::fault(format!("PlayerView decode: {error:?}"))
                })?;
                if decoded != view {
                    return Err(ComplianceError::fault(
                        "PlayerView round trip changed permitted facts",
                    ));
                }
                if self.root_order_audit {
                    crate::recipient_root_case_audit::check(engine, &decoded, projection)?;
                }
                Ok((*player, decoded))
            })
            .collect::<Result<BTreeMap<_, _>, ComplianceError>>()?;
        let views = Arc::new(views);
        self.observation = Some(CheckedObservation {
            position,
            views: Arc::clone(&views),
        });
        Ok(views)
    }

    pub(super) fn cast_is_offered(
        &mut self,
        engine: &MagicEngine,
        player: PlayerId,
        object: ObjectId,
    ) -> Result<bool, ComplianceError> {
        let views = self.observe(engine)?;
        let handle = self
            .projections
            .get(&player)
            .and_then(|projection| projection.issued_handle(object))
            .ok_or_else(|| {
                ComplianceError::unsupported("PlayerView cast probe source is not visible")
            })?;
        let view = views
            .get(&player)
            .ok_or_else(|| ComplianceError::fault("PlayerView cast probe player"))?;
        Ok(view.view().actions.iter().any(|offer| {
            offer.kind == VisibleActionKind::CastSpell && offer.source == Some(handle)
        }))
    }

    pub(super) fn activated_ability_is_offered(
        &mut self,
        engine: &MagicEngine,
        player: PlayerId,
        object: ObjectId,
        ability_ordinal: u32,
    ) -> Result<bool, ComplianceError> {
        let views = self.observe(engine)?;
        let projection = self
            .projections
            .get(&player)
            .ok_or_else(|| ComplianceError::fault("PlayerView fixture player"))?;
        let handle = projection.issued_handle(object).ok_or_else(|| {
            ComplianceError::unsupported("PlayerView activation source is not visible")
        })?;
        let view = views
            .get(&player)
            .ok_or_else(|| ComplianceError::fault("PlayerView fixture player"))?;
        Ok(view.view().actions.iter().any(|offer| {
            offer.kind == VisibleActionKind::ActivateAbility
                && offer.source == Some(handle)
                && offer.ability_ordinal == Some(ability_ordinal)
        }))
    }

    fn submit(
        &mut self,
        engine: &mut MagicEngine,
        meta: MagicCommandMeta,
        command: MagicCommand,
    ) -> Result<MagicOutcome, ComplianceError> {
        self.submit_with_payment_policy(engine, meta, command, false)
    }

    fn submit_with_payment_policy(
        &mut self,
        engine: &mut MagicEngine,
        meta: MagicCommandMeta,
        command: MagicCommand,
        floating_only: bool,
    ) -> Result<MagicOutcome, ComplianceError> {
        if self.projections.is_empty() {
            return Ok(engine.submit(meta, command));
        }
        let views = self.observe(engine)?;
        let player = PlayerId(
            u32::try_from(
                meta.actor
                    .0
                    .checked_sub(100)
                    .ok_or_else(|| ComplianceError::fault("PlayerView fixture actor"))?,
            )
            .map_err(|_| ComplianceError::fault("PlayerView fixture actor"))?,
        );
        let view = views
            .get(&player)
            .ok_or_else(|| ComplianceError::fault("PlayerView fixture player"))?;
        // Binding can mutate projection handles even if dispatch rejects the
        // command. Any subsequent observation must validate them again.
        let issued = self.take_issued_position()?;
        let projection = self
            .projections
            .get_mut(&player)
            .expect("observed participant");
        let bound = match &command {
            // Fixture AutoPay uses the same independent recipient planner as
            // the frontend, then sends its one complete Pay through the host.
            MagicCommand::ChoosePayment {
                choice: ManaPaymentChoice::AutoPay { sacrifices },
                ..
            } => {
                let payment = view
                    .view()
                    .payment
                    .as_ref()
                    .filter(|p| p.authority == player)
                    .ok_or_else(|| {
                        ComplianceError::unsupported("PlayerView payment is not offered")
                    })?;
                let handles = sacrifices
                    .iter()
                    .map(|object| {
                        projection.issued_handle(*object).ok_or_else(|| {
                            ComplianceError::unsupported("PlayerView sacrifice is private")
                        })
                    })
                    .collect::<Result<Vec<_>, ComplianceError>>()?;
                let offered = handles
                    .iter()
                    .map(|handle| {
                        payment
                            .sacrifices
                            .iter()
                            .find(|offer| offer.object == *handle)
                            .map(|offer| offer.id)
                    })
                    .collect::<Vec<_>>();
                // The view offers the pool of the first open cost part only,
                // and the planner takes only offered picks. A later part's
                // object goes in a whole payment that needs no mana source.
                let later = offered.contains(&None);
                if offered.first() == Some(&None) || later && !payment.remaining.is_empty() {
                    // An exposed object outside the complete legal offer set
                    // is an illegal pick, rather than missing recipient support.
                    return Err(ComplianceError::recipient_rejected(
                        "PlayerView sacrifice is not offered",
                    ));
                }
                if later {
                    let whole = objects_only_payment(player, handles);
                    dispatch(engine, &issued, projection, &whole, meta)?
                } else {
                    let selected = offered.into_iter().flatten().collect::<Vec<_>>();
                    let source = vizier_magic::RecipientPaymentFactsSource;
                    vizier_magic::fault_capture::arm();
                    let report = vizier_magic::plan_recipient_payment_with_picks(
                        engine.card_pack(),
                        &view.recipient().search_request(&source, &[], 1, [0; 32]),
                        view.view(),
                        &selected,
                        vizier_magic::PaymentPlanningLimits {
                            outcome_scope: vizier_magic::PaymentOutcomeScope::CostBoundary,
                            work_per_transition: 4096,
                            ..vizier_magic::PaymentPlanningLimits::default()
                        },
                    );
                    let notes = vizier_magic::fault_capture::notes();
                    vizier_magic::fault_capture::disarm();
                    let report = report.map_err(|error| {
                        boundary_error(
                            &format!("autotap; context: {:?}", notes.subject),
                            error,
                            Some(&command),
                        )
                    })?;
                    let plan = report.plan.ok_or_else(|| {
                    let message = format!(
                        "PlayerView autotap has no payment: nodes={}, candidates={}, truncated={}",
                        report.nodes, report.candidates, report.truncated,
                    );
                    if report.truncated {
                        ComplianceError::unsupported(message)
                    } else {
                        // The independent recipient walk exhausted the complete
                        // payment domain. An exhausted budget or missing fact
                        // is handled above and cannot prove an illegal payment.
                        ComplianceError::recipient_rejected(message)
                    }
                })?;
                    let [action] = plan.decision.steps.as_slice() else {
                        return Err(ComplianceError::fault(
                            "PlayerView autotap did not return one whole payment",
                        ));
                    };
                    dispatch(engine, &issued, projection, action, meta)?
                }
            }
            // Match controls and explicit bands use the frontend's public
            // command owner. They are not moves in the bot search vocabulary.
            MagicCommand::Concede => dispatch_manual(projection, view.view(), &command)?,
            MagicCommand::DeclareAttackers { bands, .. } if !bands.is_empty() => {
                dispatch_manual(projection, view.view(), &command)?
            }
            MagicCommand::ChooseValue { .. }
            | MagicCommand::ChooseTriggerOrder { .. }
            | MagicCommand::ChooseStartingPlayer { .. }
            | MagicCommand::PlayLand { .. }
            | MagicCommand::PlayBackFace { .. }
            | MagicCommand::ActivateManaAbility { .. }
            | MagicCommand::ActivateManaAbilityWithTriggeredMana { .. }
            | MagicCommand::ActivateAbility { .. }
            | MagicCommand::TakeSpecialAction { .. }
            | MagicCommand::CastSpell { .. }
            | MagicCommand::ChooseModes { .. }
            | MagicCommand::ChooseVariables { .. }
            | MagicCommand::ChooseTargets { .. }
            | MagicCommand::ChooseObject { .. }
            | MagicCommand::ChooseTappedState { .. }
            | MagicCommand::ChooseBasicLandType { .. }
            | MagicCommand::ChooseTextWordSubstitution { .. }
            | MagicCommand::ChooseManaAbility { .. }
            | MagicCommand::ChooseDamageInterception { .. }
            | MagicCommand::ChooseReplacement { .. }
            | MagicCommand::ChooseObjectGroup { .. }
            | MagicCommand::ChooseVenture { .. }
            | MagicCommand::ChooseProliferate { .. }
            | MagicCommand::ChooseComponent { .. }
            | MagicCommand::ChooseDiscardPlacement { .. }
            | MagicCommand::DecisionCancellation { .. }
            | MagicCommand::DeclareBlockers { .. }
            | MagicCommand::AssignCombatDamage { .. }
            | MagicCommand::KeepOpeningHand
            | MagicCommand::Mulligan
            | MagicCommand::PassPriority
            | MagicCommand::DeclareAttackers { .. }
            | MagicCommand::ChoosePayment {
                choice:
                    ManaPaymentChoice::Assist { .. }
                    | ManaPaymentChoice::Contribute { .. }
                    | ManaPaymentChoice::Pay(_)
                    | ManaPaymentChoice::Kick
                    | ManaPaymentChoice::KickSecond
                    | ManaPaymentChoice::Replicate { .. }
                    | ManaPaymentChoice::Bargain
                    | ManaPaymentChoice::Teamwork
                    | ManaPaymentChoice::Buyback
                    | ManaPaymentChoice::Splice { .. }
                    | ManaPaymentChoice::PayLife
                    | ManaPaymentChoice::Cancel,
                ..
            } => {
                let action = engine
                    .player_view_action_for_command(projection, player, &command)
                    .map_err(|error| boundary_error("action binding", error, Some(&command)))?;
                prospective::verify_dispatch(engine, projection, view.view(), &command, &action)?;
                dispatch(engine, &issued, projection, &action, meta)?
            }
        };
        if floating_only
            && matches!(
                &command,
                MagicCommand::ChoosePayment {
                    choice: ManaPaymentChoice::AutoPay { .. },
                    ..
                }
            )
            && let MagicCommand::ChoosePayment {
                choice: ManaPaymentChoice::Pay(selection),
                ..
            } = &bound
            && (!selection.sources.is_empty()
                || !selection.special_sources.is_empty()
                || !selection.sacrifices.is_empty()
                || selection.phyrexian_life != 0)
        {
            return Err(ComplianceError::unsupported(
                "scenario payment requires more than floating mana",
            ));
        }
        if bound != command
            && !matches!(
                command,
                MagicCommand::ChoosePayment {
                    choice: ManaPaymentChoice::AutoPay { .. },
                    ..
                }
            )
        {
            return Err(ComplianceError::fault(
                "PlayerView dispatch changed fixture intent",
            ));
        }
        let outcome = engine.submit(meta, bound);
        self.observe(engine)?;
        Ok(outcome)
    }
}

/// A scripted client session over the same recipient export, wire codec and
/// command dispatch used by the `PlayerView` compliance runner.
pub struct PlayerViewSession {
    boundary: Boundary,
    next_command: u64,
}

impl PlayerViewSession {
    /// Start a session and validate both initial recipient views.
    ///
    /// # Errors
    ///
    /// Returns a compliance error if recipient export or wire validation fails.
    pub fn new(engine: &MagicEngine) -> Result<Self, ComplianceError> {
        Ok(Self {
            boundary: Boundary::new(ExecutionPath::PlayerView, engine, false)?,
            next_command: 1,
        })
    }

    /// Open fresh recipient projections for a fork of this session's game.
    /// The fork continues the command sequence, including commands that made
    /// no committed batch.
    ///
    /// # Errors
    /// Returns a compliance error if the fork cannot export its initial views.
    pub fn fork(&self, engine: &MagicEngine) -> Result<Self, ComplianceError> {
        let mut fork = Self::new(engine)?;
        fork.next_command = self.next_command;
        Ok(fork)
    }

    /// Read facts from one recipient's current round-tripped view.
    ///
    /// # Errors
    ///
    /// Returns a compliance error if the player or recipient export is invalid.
    pub fn read<T>(
        &mut self,
        engine: &MagicEngine,
        player: PlayerId,
        inspect: impl FnOnce(&PlayerView) -> T,
    ) -> Result<T, ComplianceError> {
        self.boundary
            .observe(engine)?
            .get(&player)
            .map(inspect)
            .ok_or_else(|| ComplianceError::invalid("unknown PlayerView recipient"))
    }

    /// Bind a handle selected from the same recipient's current view.
    #[must_use]
    pub fn resolve(&self, player: PlayerId, handle: u64) -> Option<ObjectId> {
        self.boundary.projections.get(&player)?.resolve(handle)
    }

    /// Send a scripted client command via recipient dispatch. Automatic
    /// payment uses floating mana alone.
    ///
    /// # Errors
    ///
    /// Returns an error if recipient binding or dispatch cannot represent the command.
    pub fn submit(
        &mut self,
        engine: &mut MagicEngine,
        player: PlayerId,
        command: MagicCommand,
    ) -> Result<MagicOutcome, ComplianceError> {
        self.next_command += 1;
        self.continue_with(engine, player, command)
    }

    /// Submit an effect-owned action by its recipient-scoped offer.
    ///
    /// # Errors
    ///
    /// Returns an error if the offer is absent or cannot be dispatched.
    pub fn take_special_offer(
        &mut self,
        engine: &mut MagicEngine,
        player: PlayerId,
        effect: vizier_magic::SemanticEffectHandle,
    ) -> Result<MagicOutcome, ComplianceError> {
        let offered = self.read(engine, player, |view| {
            view.view().actions.iter().any(|offer| {
                offer.kind == VisibleActionKind::TakeSpecialAction
                    && offer.effect_handle == Some(effect)
            })
        })?;
        if !offered {
            return Err(ComplianceError::recipient_rejected(
                "special action is not offered",
            ));
        }
        let meta = Driver::meta(engine, player, ClientCommandId(self.next_command));
        self.next_command += 1;
        self.submit_recipient_action(
            engine,
            player,
            meta,
            vizier_magic::SimulationActionKind::ActivateSpecialMana(effect),
        )
    }

    /// Select a card disclosed by the pending private component choice.
    ///
    /// # Errors
    ///
    /// Returns an error if the card is absent or the decision cannot be dispatched.
    pub fn answer_component_offer(
        &mut self,
        engine: &mut MagicEngine,
        player: PlayerId,
        definition: vizier_content_magic::CardDefId,
    ) -> Result<MagicOutcome, ComplianceError> {
        let subject = self
            .read(engine, player, |view| {
                let choice = view.view().component.as_ref()?;
                (choice.authority == player
                    && choice
                        .candidates
                        .iter()
                        .any(|offered| offered.definition == definition))
                .then_some(choice.subject)
            })?
            .ok_or_else(|| ComplianceError::recipient_rejected("component is not offered"))?;
        let id = engine.pending_command_id().ok_or_else(|| {
            ComplianceError::fault("PlayerView decision has no suspended receipt")
        })?;
        let meta = Driver::decision_meta(engine, player, subject, id);
        self.submit_recipient_action(
            engine,
            player,
            meta,
            vizier_magic::SimulationActionKind::ChooseComponent(definition),
        )
    }

    /// Submit the payer's exact selection from a decoded recipient payment offer.
    ///
    /// # Errors
    ///
    /// Returns an error if the payer has no decision or the offer binding fails.
    pub fn answer_payment_offer(
        &mut self,
        engine: &mut MagicEngine,
        authority: PlayerId,
        selection: vizier_magic::SimulationPaymentSelection,
    ) -> Result<MagicOutcome, ComplianceError> {
        let subject = self
            .read(engine, authority, |recipient| {
                recipient
                    .view()
                    .payment
                    .as_ref()
                    .and_then(|payment| (payment.authority == authority).then_some(payment.subject))
            })?
            .ok_or_else(|| ComplianceError::recipient_rejected("payment is not offered"))?;
        let id = engine.pending_command_id().ok_or_else(|| {
            ComplianceError::fault("PlayerView decision has no suspended receipt")
        })?;
        let meta = Driver::decision_meta(engine, authority, subject, id);
        self.submit_recipient_action(
            engine,
            authority,
            meta,
            vizier_magic::SimulationActionKind::Pay(selection),
        )
    }

    fn submit_recipient_action(
        &mut self,
        engine: &mut MagicEngine,
        player: PlayerId,
        meta: MagicCommandMeta,
        kind: vizier_magic::SimulationActionKind,
    ) -> Result<MagicOutcome, ComplianceError> {
        let action = vizier_magic::SimulationAction { player, kind };
        let issued = self.boundary.take_issued_position()?;
        let projection = self
            .boundary
            .projections
            .get_mut(&player)
            .ok_or_else(|| ComplianceError::fault("missing PlayerView projection"))?;
        let command = dispatch(engine, &issued, projection, &action, meta)?;
        let outcome = engine.submit(meta, command);
        self.boundary.observe(engine)?;
        Ok(outcome)
    }

    /// Answer a pending decision using the recipient's authority and subject.
    ///
    /// # Errors
    ///
    /// Returns an error when the receipt is missing or recipient dispatch fails.
    pub fn answer(
        &mut self,
        engine: &mut MagicEngine,
        authority: PlayerId,
        subject: PlayerId,
        command: MagicCommand,
    ) -> Result<MagicOutcome, ComplianceError> {
        let id = engine.pending_command_id().ok_or_else(|| {
            ComplianceError::fault("PlayerView decision has no suspended receipt")
        })?;
        let meta = Driver::decision_meta(engine, authority, subject, id);
        self.boundary
            .submit_with_payment_policy(engine, meta, command, true)
    }

    /// Answer a suspended command using the same receipt identity.
    ///
    /// # Errors
    ///
    /// Returns an error if recipient binding or dispatch cannot represent the answer.
    pub fn continue_with(
        &mut self,
        engine: &mut MagicEngine,
        player: PlayerId,
        command: MagicCommand,
    ) -> Result<MagicOutcome, ComplianceError> {
        let meta = Driver::meta(engine, player, ClientCommandId(self.next_command - 1));
        self.boundary
            .submit_with_payment_policy(engine, meta, command, true)
    }
}

impl Driver {
    pub(super) fn submit_new(
        &mut self,
        engine: &mut MagicEngine,
        actor: PlayerId,
        command: MagicCommand,
    ) -> Result<MagicOutcome, ComplianceError> {
        let command_id = self.take_command_id();
        self.submit(engine, Self::meta(engine, actor, command_id), command)
    }

    pub(super) fn take_command_id(&mut self) -> ClientCommandId {
        let command = ClientCommandId(self.next_command);
        self.next_command += 1;
        command
    }

    pub(super) fn meta(
        engine: &MagicEngine,
        player: PlayerId,
        command_id: ClientCommandId,
    ) -> MagicCommandMeta {
        Self::decision_meta(engine, player, player, command_id)
    }

    pub(super) fn decision_meta(
        engine: &MagicEngine,
        authority: PlayerId,
        player: PlayerId,
        command_id: ClientCommandId,
    ) -> MagicCommandMeta {
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id,
            // A script names a controlled player for that player's own
            // decisions, which the controller sends (CR 723.5).
            actor: ActorId(
                100 + u64::from(if authority == player {
                    engine.decision_authority_for(player).unwrap_or(authority).0
                } else {
                    authority.0
                }),
            ),
            player,
            base_revision: engine.state().revision(),
            origin: CommandOrigin::Player,
        }
    }

    pub(super) fn submit(
        &mut self,
        engine: &mut MagicEngine,
        meta: MagicCommandMeta,
        command: MagicCommand,
    ) -> Result<MagicOutcome, ComplianceError> {
        self.player_views.submit(engine, meta, command)
    }
}

/// A whole payment of the named objects, in the order of the cost parts.
fn objects_only_payment(player: PlayerId, handles: Vec<u64>) -> vizier_magic::SimulationAction {
    let selection = vizier_magic::SimulationPaymentSelection {
        sacrifices: handles
            .into_iter()
            .map(vizier_magic::AnalysisHandle)
            .collect(),
        ..vizier_magic::SimulationPaymentSelection::default()
    };
    vizier_magic::SimulationAction {
        player,
        kind: vizier_magic::SimulationActionKind::Pay(selection),
    }
}

fn dispatch(
    engine: &MagicEngine,
    issued: &PlayerViewFence,
    projection: &mut ViewerProjection,
    action: &vizier_magic::SimulationAction,
    meta: MagicCommandMeta,
) -> Result<MagicCommand, ComplianceError> {
    let bytes = encode_recipient_action(action);
    let decoded = decode_recipient_action(&bytes)
        .map_err(|error| ComplianceError::fault(format!("PlayerView action decode: {error:?}")))?;
    let (bound_meta, bound) = engine
        .player_view_dispatch_at(issued, projection, &decoded, meta.actor, meta.command_id)
        .map_err(|error| boundary_error("dispatch", error, None))?;
    // The view offers the controller each decision of a controlled player, so
    // a script that names the controller for one names the wrong player.
    if bound_meta.player != meta.player {
        return Err(ComplianceError::recipient_rejected(
            "the action is a decision of another player",
        ));
    }
    if bound_meta != meta {
        return Err(ComplianceError::fault(
            "PlayerView dispatch changed command scope",
        ));
    }
    Ok(bound)
}

fn dispatch_manual(
    projection: &ViewerProjection,
    view: &vizier_magic::MagicView,
    command: &MagicCommand,
) -> Result<MagicCommand, ComplianceError> {
    let expected = match command {
        MagicCommand::Concede => VisibleActionKind::Concede,
        MagicCommand::DeclareAttackers { .. } => VisibleActionKind::DeclareAttackers,
        MagicCommand::ChooseValue { .. }
        | MagicCommand::ChooseTriggerOrder { .. }
        | MagicCommand::ChooseStartingPlayer { .. }
        | MagicCommand::PlayLand { .. }
        | MagicCommand::PlayBackFace { .. }
        | MagicCommand::ActivateManaAbility { .. }
        | MagicCommand::ActivateManaAbilityWithTriggeredMana { .. }
        | MagicCommand::ActivateAbility { .. }
        | MagicCommand::TakeSpecialAction { .. }
        | MagicCommand::CastSpell { .. }
        | MagicCommand::ChooseModes { .. }
        | MagicCommand::ChooseVariables { .. }
        | MagicCommand::ChooseTargets { .. }
        | MagicCommand::ChooseObject { .. }
        | MagicCommand::ChooseTappedState { .. }
        | MagicCommand::ChooseBasicLandType { .. }
        | MagicCommand::ChooseTextWordSubstitution { .. }
        | MagicCommand::ChooseManaAbility { .. }
        | MagicCommand::ChooseDamageInterception { .. }
        | MagicCommand::ChooseReplacement { .. }
        | MagicCommand::ChooseObjectGroup { .. }
        | MagicCommand::ChooseVenture { .. }
        | MagicCommand::ChooseProliferate { .. }
        | MagicCommand::ChooseComponent { .. }
        | MagicCommand::ChooseDiscardPlacement { .. }
        | MagicCommand::DecisionCancellation { .. }
        | MagicCommand::DeclareBlockers { .. }
        | MagicCommand::AssignCombatDamage { .. }
        | MagicCommand::KeepOpeningHand
        | MagicCommand::Mulligan
        | MagicCommand::PassPriority
        | MagicCommand::ChoosePayment {
            choice:
                ManaPaymentChoice::Assist { .. }
                | ManaPaymentChoice::Contribute { .. }
                | ManaPaymentChoice::Pay(_)
                | ManaPaymentChoice::Kick
                | ManaPaymentChoice::KickSecond
                | ManaPaymentChoice::Replicate { .. }
                | ManaPaymentChoice::Bargain
                | ManaPaymentChoice::Teamwork
                | ManaPaymentChoice::Buyback
                | ManaPaymentChoice::Splice { .. }
                | ManaPaymentChoice::PayLife
                | ManaPaymentChoice::Cancel
                | ManaPaymentChoice::AutoPay { .. },
            ..
        } => return Err(ComplianceError::fault("PlayerView manual command owner")),
    };
    if !view.actions.iter().any(|offer| offer.kind == expected) {
        return Err(ComplianceError::recipient_rejected(format!(
            "PlayerView manual action is not offered: {command:?}"
        )));
    }
    let encoded =
        vizier_magic_wire::encode_command(command, |object| projection.issued_handle(object))
            .map_err(|error| {
                ComplianceError::unsupported(format!(
                    "PlayerView manual command binding: {error:?}"
                ))
            })?;
    let decoded =
        vizier_protocol::vizier::mtg::v2::MagicCommand::decode(encoded.encode_to_vec().as_slice())
            .map_err(|error| {
                ComplianceError::fault(format!("PlayerView manual command decode: {error:?}"))
            })?;
    vizier_magic_wire::decode_command(decoded, |handle| projection.resolve(handle), &view.actions)
        .map_err(|error| {
            ComplianceError::fault(format!("PlayerView manual command dispatch: {error:?}"))
        })
}

fn boundary_error(
    stage: &str,
    error: vizier_magic::SimulationError,
    command: Option<&MagicCommand>,
) -> ComplianceError {
    let message = format!("PlayerView {stage}: {error:?}; intent={command:?}");
    if error == vizier_magic::SimulationError::InvalidAction {
        ComplianceError::recipient_rejected(message)
    } else {
        // Missing knowledge, unsupported vocabulary, reconstruction faults and
        // exhausted budgets are never evidence that a scripted action is illegal.
        ComplianceError::unsupported(message)
    }
}

#[cfg(test)]
#[path = "execute_player_view_cache_tests.rs"]
mod cache_tests;
