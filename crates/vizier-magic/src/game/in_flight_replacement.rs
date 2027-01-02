use super::{
    CardComponentId, DiscardPlacementSelection, EngineFault, InFlightAction, InFlightStage,
    InFlightSubject, MagicCommandMeta, MagicState, ObjectGroupChoiceSpec, ObjectGroupSelection,
    ObjectId, PendingReplacementOption, RuleReplacementProposal, RuleReplacementSelection,
    decision_id,
};
use vizier_core::CanonicalHasher;

pub(super) fn hash_selections(hash: &mut CanonicalHasher, selections: &[RuleReplacementSelection]) {
    hash.u64(
        selections
            .len()
            .try_into()
            .expect("replacement selection count"),
    );
    for selection in selections {
        super::hash_replacement_proposal(hash, &selection.proposal);
        if let Some(selected) = selection.selected {
            hash.tag(1);
            super::hash_replacement_option(hash, selected);
        } else {
            hash.tag(0);
        }
        if let Some(program) = selection.applied_program {
            hash.tag(1);
            hash.u32(program.index());
        } else {
            hash.tag(0);
        }
    }
}

pub(super) fn hash_component_choice(
    hash: &mut CanonicalHasher,
    source: Option<ObjectId>,
    candidates: &[CardComponentId],
    chosen: Option<CardComponentId>,
) {
    if let Some(source) = source {
        hash.tag(1);
        super::hash_object(hash, source);
    } else {
        hash.tag(0);
    }
    hash.u64(
        candidates
            .len()
            .try_into()
            .expect("component candidate count"),
    );
    for component in candidates {
        hash.u32(component.index());
    }
    if let Some(component) = chosen {
        hash.tag(1);
        hash.u32(component.index());
    } else {
        hash.tag(0);
    }
}

impl InFlightAction {
    pub(crate) fn continue_evaluated_choice(
        &mut self,
        player: vizier_core::PlayerId,
        stage: InFlightStage,
        evaluation: crate::state::ProgramEvaluation,
        retain_answers: bool,
    ) -> Result<(), EngineFault> {
        use crate::state::EvaluationRequest;

        let prior_request = self
            .evaluation
            .as_ref()
            .and_then(|value| value.requests.front());
        let evaluated_payment = matches!(self.stage, InFlightStage::Payment(_))
            && matches!(
                prior_request,
                Some(EvaluationRequest::ManaPayment(_) | EvaluationRequest::CounterPayment(_))
            );
        let later_tax_mode = matches!(prior_request, Some(EvaluationRequest::CounterPayment(_)))
            && self.evaluation.as_ref().is_some_and(|prior| {
                prior.mode_ordinal.is_some() && prior.mode_ordinal < evaluation.mode_ordinal
            });
        let effect_entry = matches!(
            self.stage,
            InFlightStage::Targets { .. }
                | InFlightStage::Variables { .. }
                | InFlightStage::EntryValues(_)
                | InFlightStage::ObjectChoice { .. }
        ) && matches!(prior_request, Some(EvaluationRequest::EntryInteger(_)));
        let bounded_draw_choice = matches!(self.stage, InFlightStage::Variables { .. })
            && matches!(
                prior_request,
                Some(EvaluationRequest::BoundedPlayerDraws(_) | EvaluationRequest::Bidding(_))
            );
        let aura_entry = matches!(self.stage, InFlightStage::Targets { .. })
            && crate::game::resolution_evaluation::region_card_move::selected_aura(self).is_some();
        let pile_nomination = matches!(
            self.stage,
            InFlightStage::PlayerChoice {
                purpose: super::PlayerChoicePurpose::ResolutionOpponent,
                ..
            }
        ) && self.evaluation.as_ref().is_some_and(|value| {
            crate::game::resolution_evaluation::public_library_piles::request(value).is_some()
        });
        if !matches!(
            self.stage,
            InFlightStage::DamageOrder { .. }
                | InFlightStage::ObjectChoice { .. }
                | InFlightStage::PlayerChoice {
                    purpose: super::PlayerChoicePurpose::Clash,
                    ..
                }
        ) && !evaluated_payment
            && !effect_entry
            && !aura_entry
            && !pile_nomination
            && !bounded_draw_choice
        {
            self.validate_replacement_stage()?;
        }
        // A revealed-hand spell can hand the chosen discard to that card's
        // owner for Library of Leng. The only evaluator change is consumption
        // of the authenticated mandatory, one-card request.
        let revealed_discard_placement = matches!(
            (&self.stage, prior_request, &stage),
            (
                InFlightStage::ObjectChoice { candidates, chosen },
                Some(EvaluationRequest::Discard(request)),
                InFlightStage::DiscardPlacementChoice { source: Some(_), cards },
            ) if request.revealed_spell_types.is_some()
                && request.count == 1
                && request.chooser == self.decision_player
                && request.player == player
                && request.player != request.chooser
                && cards.len() == 1
                && candidates.contains(&cards[0])
                && chosen.is_empty()
                && !retain_answers
                && self.evaluation.as_ref().is_some_and(|prior| {
                    let mut expected = prior.clone();
                    expected.requests.pop_front();
                    expected == evaluation
                })
        );
        // A spell that waits at a held discard asks the next owner too.
        let held_discard_placement = evaluation.awaits_discard_placement
            && matches!(stage, InFlightStage::DiscardPlacementChoice { .. });
        // A spell that puts cards into play asks its next entry question too.
        let asks_entry = matches!(
            evaluation.requests.front(),
            Some(EvaluationRequest::EntryInteger(_))
        );
        if (!later_tax_mode && self
            .evaluation
            .as_ref()
            .is_none_or(|value| value.program != evaluation.program))
            || !(matches!(self.subject, InFlightSubject::ResolutionAbility(_))
                || matches!(self.subject, InFlightSubject::ResolutionSpell(_))
                    && (revealed_discard_placement
                        || held_discard_placement
                        || effect_entry && asks_entry))
            || !match &stage {
                InFlightStage::Targets { .. } => matches!(
                    evaluation.requests.front(),
                    Some(
                        crate::state::EvaluationRequest::EntryInteger(_)
                            // New targets follow a paid or refused cost.
                            | crate::state::EvaluationRequest::Retarget(_)
                            | crate::state::EvaluationRequest::RegionCardMove(
                                crate::state::RegionCardMoveInstruction {
                                    entering_aura: Some(_),
                                    ..
                                }
                            )
                    )
                ),
                InFlightStage::Variables { .. } => matches!(
                    evaluation.requests.front(),
                    Some(EvaluationRequest::EntryInteger(_) | EvaluationRequest::BoundedPlayerDraws(_) | EvaluationRequest::Bidding(_))
                ),
                InFlightStage::EntryValues(_) => matches!(
                    evaluation.requests.front(),
                    Some(EvaluationRequest::EntryInteger(_))
                ),
                InFlightStage::PlayerChoice {
                    purpose: super::PlayerChoicePurpose::Clash,
                    ..
                } => matches!(
                    evaluation.requests.front(),
                    Some(crate::state::EvaluationRequest::Clash(_))
                ),
                InFlightStage::PlayerChoice {
                    purpose: super::PlayerChoicePurpose::ResolutionOpponent,
                    ..
                } => matches!(
                    evaluation.requests.front(),
                    Some(crate::state::EvaluationRequest::PublicLibraryPiles(_))
                ),
                InFlightStage::DamageOrder { .. } => matches!(
                    evaluation.requests.front(),
                    Some(crate::state::EvaluationRequest::Damage(_))
                ),
                InFlightStage::Payment(_) => matches!(
                    evaluation.requests.front(),
                    Some(EvaluationRequest::ManaPayment(_) | EvaluationRequest::CounterPayment(_))
                ),
                // The owner of a commander answers before the next instruction
                // does anything.
                InFlightStage::DiscardPlacementChoice { .. }
                | InFlightStage::ObjectGroupChoice {
                    kind: crate::ObjectGroupChoiceKind::CommanderReturn,
                    ..
                }
                | InFlightStage::ReplacementChoice {
                    proposal: RuleReplacementProposal::TokenCreation { .. },
                    ..
                } => evaluation.requests.is_empty(),
                InFlightStage::ValueChoice { .. } => matches!(
                    evaluation.requests.front(),
                    Some(
                        crate::state::EvaluationRequest::ValueChoice(_)
                            | crate::state::EvaluationRequest::AdjustExistingCounters(_)
                            | crate::state::EvaluationRequest::CounterChoice(_)
                            | crate::state::EvaluationRequest::PublicLibraryPiles(_)
                            | crate::state::EvaluationRequest::Vote(_)
                    )
                ),
                InFlightStage::ObjectChoice { .. } => {
                    evaluation.requests.is_empty()
                        // An entry copy can follow any choice that led to the entry.
                        || asks_entry
                        || matches!(
                            evaluation.requests.front(),
                            Some(
                                crate::state::EvaluationRequest::Discard(_)
                                    | crate::state::EvaluationRequest::RandomHandLife(_)
                                    | crate::state::EvaluationRequest::PerformBlight(_)
                                    | crate::state::EvaluationRequest::CloakSubset(_)
                                    | crate::state::EvaluationRequest::Populate(_)
                                    | crate::state::EvaluationRequest::SourceChoice(_)
                            )
                        )
                        || matches!(
                            evaluation.requests.front(),
                            Some(crate::state::EvaluationRequest::DrawCast(
                                crate::state::DrawCastInstruction {
                                    exile_play: Some(crate::state::ExilePlayStage::PlayArrivals),
                                    selected: None,
                                    ..
                                } | crate::state::DrawCastInstruction {
                                    offer: Some(_),
                                    selected: None,
                                    ..
                                }
                            ))
                        )
                }
                InFlightStage::ObjectGroupChoice { .. }
                    if effect_entry && matches!(evaluation.requests.front(), Some(EvaluationRequest::EntryDevour(_))) => true,
                InFlightStage::ObjectGroupChoice { .. }
                    if matches!(
                        evaluation.requests.front(),
                        Some(
                            crate::state::EvaluationRequest::Scry(_)
                                | crate::state::EvaluationRequest::SimultaneousSacrifice(_)
                                | crate::state::EvaluationRequest::PlayersObjectSelection(_)
                                | crate::state::EvaluationRequest::ResourcePayment(
                                    crate::state::ResourcePaymentInstruction {
                                        resource: vizier_rules::ResourcePaymentKind::SacrificeArtifactCreatureAndLand,
                                        ..
                                    }
                                )
                        )
                    ) =>
                {
                    true
                }
                // The next question of one destruction.
                InFlightStage::ReplacementChoice {
                    proposal:
                        RuleReplacementProposal::Destruction { .. }
                        | RuleReplacementProposal::DeathZoneMove { .. },
                    ..
                } if evaluation.requests.is_empty() => true,
                InFlightStage::ReplacementChoice { .. }
                | InFlightStage::ProliferateChoice { .. }
                | InFlightStage::VentureChoice { .. }
                | InFlightStage::ObjectGroupChoice { .. }
                | InFlightStage::ComponentChoice { .. } => {
                    evaluation.pending_draw().is_some()
                        || matches!(
                            evaluation.requests.front(),
                            Some(
                                crate::state::EvaluationRequest::Clash(_)
                                    | crate::state::EvaluationRequest::ObjectSelection(_)
                                    | crate::state::EvaluationRequest::PublicLibraryPiles(_)
                                    | crate::state::EvaluationRequest::Vote(_)
                                    | crate::state::EvaluationRequest::Discover(_)
                                    | crate::state::EvaluationRequest::BasicLandSearch(_)
                                    | crate::state::EvaluationRequest::RegionCardMove(_)
                                    | crate::state::EvaluationRequest::CoordinatedLandSelection(_)
                                    | crate::state::EvaluationRequest::Proliferate(_)
                                    | crate::state::EvaluationRequest::Venture(_)
                                    | crate::state::EvaluationRequest::LibraryTopChoice(_)
                                    | crate::state::EvaluationRequest::Scry(_)
                            )
                        )
                }
                _ => false,
            }
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        if evaluated_payment {
            self.clear_mana_sources();
            self.activated_special_mana.clear();
            self.spent_floating.clear();
        }
        if !retain_answers {
            self.rule_replacement_selections.clear();
            self.object_group_selections.clear();
            self.discard_placement_selections.clear();
        }
        self.decision_player = player;
        self.stage = stage;
        self.evaluation = Some(evaluation);
        self.advance_replacement_decision()
    }

    #[doc(hidden)]
    pub fn for_replacement_choice(
        state: &MagicState,
        meta: MagicCommandMeta,
        decision_player: vizier_core::PlayerId,
        subject: InFlightSubject,
        proposal: RuleReplacementProposal,
        options: Vec<PendingReplacementOption>,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            decision_player,
            subject,
            InFlightStage::ReplacementChoice { proposal, options },
        )
    }

    pub(crate) fn select_replacement(
        &mut self,
        selected: Option<PendingReplacementOption>,
        applied_program: Option<vizier_content_magic::ProgramId>,
    ) -> Result<(), EngineFault> {
        let InFlightStage::ReplacementChoice { proposal, options } = &mut self.stage else {
            return Err(EngineFault::InvalidInFlightCursor);
        };
        if selected.is_some_and(|selected| !options.contains(&selected)) {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        let selection = RuleReplacementSelection {
            proposal: proposal.clone(),
            selected,
            applied_program,
        };
        if !selection.is_valid() {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        self.rule_replacement_selections.push(selection);
        self.refresh_hash();
        Ok(())
    }

    #[doc(hidden)]
    pub fn continue_replacement_choice(
        &mut self,
        decision_player: vizier_core::PlayerId,
        proposal: RuleReplacementProposal,
        options: Vec<PendingReplacementOption>,
    ) -> Result<(), EngineFault> {
        match &self.stage {
            InFlightStage::ReplacementChoice { .. }
            | InFlightStage::ObjectGroupChoice { .. }
            | InFlightStage::ComponentChoice { .. }
            | InFlightStage::DiscardPlacementChoice { .. } => {}
            InFlightStage::ObjectChoice { .. } | InFlightStage::Targets { .. }
                if matches!(
                    self.subject,
                    InFlightSubject::ResolutionAbility(_) | InFlightSubject::ResolutionSpell(_)
                ) && self.evaluation.is_some()
                    && matches!(proposal, RuleReplacementProposal::TokenCreation { .. }) => {}
            InFlightStage::ObjectChoice { .. }
                if self.subject == InFlightSubject::TurnBoundary
                    && matches!(
                        proposal,
                        RuleReplacementProposal::DeathZoneMove { .. }
                            | RuleReplacementProposal::Destruction { .. }
                    ) => {}
            _ => return Err(EngineFault::InvalidInFlightCursor),
        }
        self.decision_player = decision_player;
        self.stage = InFlightStage::ReplacementChoice { proposal, options };
        self.advance_replacement_decision()?;
        Ok(())
    }

    pub(super) fn validate_replacement_history_stage(&self) -> Result<(), EngineFault> {
        if self
            .rule_replacement_selections
            .iter()
            .any(|selection| !selection.is_valid())
        {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        if self.rule_replacement_selections.is_empty() {
            return Ok(());
        }
        let turn_untap = matches!(self.subject, InFlightSubject::TurnUntap(_))
            && matches!(
                self.stage,
                InFlightStage::ObjectChoice { .. }
                    | InFlightStage::TapStateChoice {
                        optional_untap: Some(_),
                        ..
                    }
            )
            && self.rule_replacement_selections.iter().all(|selection| {
                matches!(selection.proposal, RuleReplacementProposal::Turn { .. })
            });
        let evaluated_draw = self
            .evaluation
            .as_ref()
            .is_some_and(|value| value.pending_draw().is_some())
            && matches!(
                self.stage,
                InFlightStage::ObjectGroupChoice { .. } | InFlightStage::ComponentChoice { .. }
            )
            && self.rule_replacement_selections.iter().all(|selection| {
                matches!(selection.proposal, RuleReplacementProposal::Draw { .. })
            });
        let sba_object = self.subject == InFlightSubject::TurnBoundary
            && matches!(self.stage, InFlightStage::ObjectChoice { .. })
            && self.rule_replacement_selections.iter().all(|selection| {
                matches!(
                    selection.proposal,
                    RuleReplacementProposal::Destruction { .. }
                )
            });
        if matches!(self.stage, InFlightStage::ReplacementChoice { .. })
            || turn_untap
            || evaluated_draw
            || sba_object
        {
            Ok(())
        } else {
            Err(EngineFault::InvalidInFlightCursor)
        }
    }

    #[doc(hidden)]
    pub fn for_object_group_choice(
        state: &MagicState,
        meta: MagicCommandMeta,
        decision_player: vizier_core::PlayerId,
        subject: InFlightSubject,
        choice: ObjectGroupChoiceSpec,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            decision_player,
            subject,
            InFlightStage::ObjectGroupChoice {
                source: choice.source,
                kind: choice.kind,
                minimum: choice.minimum,
                maximum: choice.maximum,
                ordered: choice.ordered,
                candidates: choice.candidates,
            },
        )
    }

    #[doc(hidden)]
    pub fn for_component_choice(
        state: &MagicState,
        meta: MagicCommandMeta,
        decision_player: vizier_core::PlayerId,
        subject: InFlightSubject,
        source: Option<ObjectId>,
        candidates: Vec<CardComponentId>,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            decision_player,
            subject,
            InFlightStage::ComponentChoice {
                source,
                candidates,
                chosen: None,
            },
        )
    }

    #[doc(hidden)]
    pub fn select_component(&mut self, component: CardComponentId) -> Result<(), EngineFault> {
        let InFlightStage::ComponentChoice {
            candidates, chosen, ..
        } = &mut self.stage
        else {
            return Err(EngineFault::InvalidInFlightCursor);
        };
        if chosen.is_some() || !candidates.contains(&component) {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        *chosen = Some(component);
        self.refresh_hash();
        Ok(())
    }

    #[doc(hidden)]
    pub fn for_discard_placement_choice(
        state: &MagicState,
        meta: MagicCommandMeta,
        decision_player: vizier_core::PlayerId,
        subject: InFlightSubject,
        source: Option<ObjectId>,
        cards: Vec<ObjectId>,
    ) -> Result<Self, EngineFault> {
        Self::new(
            state,
            meta,
            decision_player,
            subject,
            InFlightStage::DiscardPlacementChoice { source, cards },
        )
    }

    #[doc(hidden)]
    pub fn select_object_group(&mut self, objects: Vec<ObjectId>) -> Result<(), EngineFault> {
        if self.try_select_object_group(objects)? {
            Ok(())
        } else {
            Err(EngineFault::InvalidInFlightCursor)
        }
    }

    /// A well-formed choice can receive an illegal answer. Rejecting it must
    /// preserve the pending request for a subsequent legal command.
    pub(super) fn try_select_object_group(
        &mut self,
        objects: Vec<ObjectId>,
    ) -> Result<bool, EngineFault> {
        let InFlightStage::ObjectGroupChoice {
            source,
            kind,
            minimum,
            maximum,
            ordered,
            candidates,
        } = &self.stage
        else {
            return Err(EngineFault::InvalidInFlightCursor);
        };
        let valid = vizier_engine::target::validate_selection(
            &objects,
            vizier_engine::target::SelectionLimits {
                minimum: *minimum,
                maximum: *maximum,
                allow_repeated: false,
            },
            |object| Ok::<_, EngineFault>(candidates.contains(object)),
        )?;
        if !valid {
            return Ok(false);
        }
        self.object_group_selections.push(ObjectGroupSelection {
            choice: ObjectGroupChoiceSpec {
                source: *source,
                kind: *kind,
                minimum: *minimum,
                maximum: *maximum,
                ordered: *ordered,
                candidates: candidates.clone(),
            },
            objects,
        });
        self.refresh_hash();
        Ok(true)
    }

    pub(crate) fn continue_object_group_choice(
        &mut self,
        decision_player: vizier_core::PlayerId,
        choice: ObjectGroupChoiceSpec,
    ) -> Result<(), EngineFault> {
        self.validate_replacement_stage()?;
        self.decision_player = decision_player;
        self.stage = InFlightStage::ObjectGroupChoice {
            source: choice.source,
            kind: choice.kind,
            minimum: choice.minimum,
            maximum: choice.maximum,
            ordered: choice.ordered,
            candidates: choice.candidates,
        };
        self.advance_replacement_decision()?;
        Ok(())
    }

    #[doc(hidden)]
    pub fn select_discard_placement(
        &mut self,
        library_top: Vec<ObjectId>,
    ) -> Result<(), EngineFault> {
        let InFlightStage::DiscardPlacementChoice { source, cards } = &self.stage else {
            return Err(EngineFault::InvalidInFlightCursor);
        };
        let unique = library_top
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>();
        if unique.len() != library_top.len() || library_top.iter().any(|card| !cards.contains(card))
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        self.discard_placement_selections
            .push(DiscardPlacementSelection {
                source: *source,
                cards: cards.clone(),
                library_top,
            });
        self.refresh_hash();
        Ok(())
    }

    pub(crate) fn continue_discard_placement_choice(
        &mut self,
        decision_player: vizier_core::PlayerId,
        source: Option<ObjectId>,
        cards: Vec<ObjectId>,
    ) -> Result<(), EngineFault> {
        self.validate_replacement_stage()?;
        self.decision_player = decision_player;
        self.stage = InFlightStage::DiscardPlacementChoice { source, cards };
        self.advance_replacement_decision()?;
        Ok(())
    }

    fn validate_replacement_stage(&self) -> Result<(), EngineFault> {
        matches!(
            self.stage,
            InFlightStage::ReplacementChoice { .. }
                | InFlightStage::ObjectGroupChoice { .. }
                | InFlightStage::ComponentChoice { .. }
                | InFlightStage::DiscardPlacementChoice { .. }
                | InFlightStage::ValueChoice { .. }
        )
        .then_some(())
        .ok_or(EngineFault::InvalidInFlightCursor)
    }

    fn advance_replacement_decision(&mut self) -> Result<(), EngineFault> {
        self.decision = decision_id(self.base_transaction, self.stage.tag())?;
        self.bump_decision_revision()?;
        self.refresh_hash();
        Ok(())
    }
}

/// Suspend on an object-group choice: continue the in-flight action when one
/// exists, otherwise start one for `subject`, then project the decision.
pub(in crate::game) fn suspend_object_group_choice(
    engine: &mut crate::game::MagicEngine,
    meta: crate::game::MagicCommandMeta,
    player: vizier_core::PlayerId,
    subject: InFlightSubject,
    choice: crate::ObjectGroupChoiceSpec,
) -> crate::game::MagicOutcome {
    let in_flight = match engine.in_flight.take() {
        Some(mut value) => {
            if let Err(error) = value.continue_object_group_choice(player, choice) {
                engine.in_flight = Some(value);
                return crate::game::command::faulted(error);
            }
            value
        }
        None => match InFlightAction::for_object_group_choice(
            &engine.state,
            meta,
            player,
            subject,
            choice,
        ) {
            Ok(value) => value,
            Err(error) => return crate::game::command::faulted(error),
        },
    };
    engine.in_flight = Some(in_flight);
    crate::game::MagicOutcome::SuspendedObjectGroup(
        engine
            .pending_object_group_decision()
            .expect("stored object-group decision projects"),
    )
}
