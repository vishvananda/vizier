use vizier_content_magic::{ResolutionSacrificeDefinition, ResolutionSacrificeOutcome};
use vizier_core::{ObjectId, PlayerId};

use super::command::{faulted, rejected};
use super::resolution_object_choice::finish as finish_resolution_object_choice;
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    PendingObjectChoiceDecision,
};
use crate::state::{ObjectRole, RegionPlacement, ZoneChangeRequest, ZoneKind};

#[path = "object_choice_evaluated.rs"]
mod evaluated;
#[path = "object_choice_exile.rs"]
mod exile;
#[path = "object_choice_keyword_cast.rs"]
mod keyword_cast;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ObjectChoiceContext {
    CipherEncode,
    IgnoreAttachedRestrictions,
    AttackerPaymentOrder,
    FirstWillingPaymentChoice,
    Bolster,
    Amass,
    StagedSpellSacrifice,
    StagedSpellObjectChoice,
    ResolutionObjectChoice,
    UpkeepOpponentControl,
    Sacrifice,
    Reassignment,
    Cleanup,
    Discard,
    Destruction,
    Blight,
    Populate,
    CloakSubset,
    Prevention,
    Optional,
    AttachmentReassignment,
    LibraryTopReorder,
    LibraryTopExile,
    OrderedZoneMove,
    RepeatedGraveyardChoice,
    DefenderPartition,
    RandomBlockPile,
    ControlledHandCardPlay,
    FaceDownCreatureCast,
    CascadeCast,
    SuspendCast,
    MadnessCast,
    MiracleCast,
    OptionalDestruction,
    CopyEntry,
    EvaluatedEntryCopy,
    LibrarySearch,
    TargetHandToLibraryThenSearch,
    Untap,
    ResolutionPermanentSelection,
    ResolutionDiscard,
    ResolutionResourcePayment,
    RandomHandLifePayment,
    ResolutionAntePayment,
    LegendRule,
    LinkedExileMana,
    PlotLibrary,
}

impl MagicEngine {
    /// The projection uses the same optional-choice proof as native resume.
    pub(super) fn object_choice_can_cancel(&self) -> bool {
        let Some(cursor) = &self.in_flight else {
            return false;
        };
        let super::in_flight::InFlightStage::ObjectChoice { candidates, chosen } = &cursor.stage
        else {
            return false;
        };
        self.object_choice_context(cursor.subject, candidates, chosen, false)
            .is_some()
    }

    fn object_choice_context(
        &self,
        subject: super::in_flight::InFlightSubject,
        candidates: &[ObjectId],
        chosen: &[ObjectId],
        mandatory_choice: bool,
    ) -> Option<ObjectChoiceContext> {
        let matches = |expected: Option<Vec<ObjectId>>| expected.as_deref() == Some(candidates);
        if subject == super::in_flight::InFlightSubject::TurnBoundary {
            // The only boundary-owned object choice is rule 704.5j. Its live
            // group must still exist, still be anchored on the same permanent,
            // and still offer exactly the candidates the decision published.
            let anchor = super::legend_rule::pending_anchor(self);
            return (mandatory_choice
                && anchor
                    .and_then(|anchor| super::legend_rule::current_candidates(self, anchor))
                    .is_some_and(|expected| same_candidate_set(&expected, candidates)))
            .then_some(ObjectChoiceContext::LegendRule);
        }
        if self
            .in_flight
            .as_ref()
            .is_some_and(|cursor| cursor.evaluation.is_some())
        {
            return evaluated::context(
                self,
                subject.object_opt()?,
                candidates,
                chosen,
                mandatory_choice,
            );
        }
        if let super::in_flight::InFlightSubject::ActivatedAbility(activation) = subject
            && mandatory_choice
            && matches(super::attached_restriction_ignore::current_candidates(
                self, activation, chosen,
            ))
        {
            return Some(ObjectChoiceContext::IgnoreAttachedRestrictions);
        }
        if let Some(object) = subject.object_opt() {
            if chosen.is_empty()
                && super::resolution_opponent_control::upkeep::creature_choice(self, object)
                    .is_some_and(|(_, expected)| same_candidate_set(&expected, candidates))
            {
                return Some(ObjectChoiceContext::UpkeepOpponentControl);
            }
            if mandatory_choice
                && matches!(
                    subject,
                    super::in_flight::InFlightSubject::ResolutionAbility(_)
                        | super::in_flight::InFlightSubject::ResolutionSpell(_)
                )
                && super::combat_target_payment::order::current_choice(self, object, chosen)
                    .is_some_and(|(_, expected)| same_candidate_set(&expected, candidates))
            {
                return Some(ObjectChoiceContext::AttackerPaymentOrder);
            }
            if mandatory_choice
                && super::destruction_life_payment::choice::current(self, object, chosen)
                    .is_some_and(|(_, expected)| same_candidate_set(&expected, candidates))
            {
                return Some(ObjectChoiceContext::FirstWillingPaymentChoice);
            }
            if matches(super::plot_library::current_candidates(self, object)) {
                return Some(ObjectChoiceContext::PlotLibrary);
            }
            if mandatory_choice && matches(super::bolster::current_spell_candidates(self, object)) {
                return Some(ObjectChoiceContext::Bolster);
            }
            if mandatory_choice && matches(super::amass::current_spell_candidates(self, object)) {
                return Some(ObjectChoiceContext::Amass);
            }
            if mandatory_choice
                && matches(
                    super::resolution_staged_spell::current_sacrifice_candidates(self, object),
                )
            {
                return Some(ObjectChoiceContext::StagedSpellSacrifice);
            }
            if let Some((_, expected, optional)) =
                super::resolution_staged_spell::current_object_choice(self, object)
                && expected == candidates
                && (mandatory_choice || optional)
            {
                return Some(ObjectChoiceContext::StagedSpellObjectChoice);
            }
            if super::library_search::current_candidates_with_chosen(self, object, chosen)
                .is_some_and(|expected| same_candidate_set(&expected, candidates))
                && (mandatory_choice
                    || super::library_search::current_choice_can_finish(self, object, chosen))
            {
                return Some(ObjectChoiceContext::LibrarySearch);
            }
            if let Some((_, expected, optional)) =
                super::resolution_object_choice::current_object_choice(self, object)
                && same_candidate_set(&expected, candidates)
                && (mandatory_choice || optional)
            {
                return Some(ObjectChoiceContext::ResolutionObjectChoice);
            }
            if self
                .current_resolution_sacrifice_candidates(object)
                .is_some_and(|expected| same_candidate_set(&expected, candidates))
                && (mandatory_choice || self.current_resolution_sacrifice_is_optional(object))
            {
                return Some(ObjectChoiceContext::Sacrifice);
            }
            if matches(self.current_combat_reassignment_candidates(object)) {
                return Some(ObjectChoiceContext::Reassignment);
            }
            if mandatory_choice
                && matches(super::marked_land::current_cleanup_candidates(self, object))
            {
                return Some(ObjectChoiceContext::Cleanup);
            }
            if let Some(context) =
                self.optional_attachment_choice_context(object, candidates, mandatory_choice)
            {
                return Some(context);
            }
            if matches(super::resolution_evaluation::random_hand_life_candidates(
                self, object,
            )) {
                return Some(ObjectChoiceContext::RandomHandLifePayment);
            }
            if matches(super::resolution_resource_payment::current_candidates(
                self, object,
            )) {
                return Some(ObjectChoiceContext::ResolutionResourcePayment);
            }
            if matches(super::resolution_ante_payment::current_candidates(
                self, object,
            )) {
                return Some(ObjectChoiceContext::ResolutionAntePayment);
            }
            if matches(super::resolution_permanent_selection::current_candidates(
                self, object, chosen,
            )) {
                return Some(ObjectChoiceContext::ResolutionPermanentSelection);
            }
            if matches(super::resolution_discard::current_candidates(
                self, object, chosen,
            )) {
                return Some(ObjectChoiceContext::ResolutionDiscard);
            }
            if super::library_top_reorder::matches_current_choice(
                self,
                object,
                candidates,
                chosen,
                mandatory_choice,
            ) {
                return Some(ObjectChoiceContext::LibraryTopReorder);
            }
            if mandatory_choice
                && matches(super::library_top_exile::current_candidates(
                    self, object, chosen,
                ))
            {
                return Some(ObjectChoiceContext::LibraryTopExile);
            }
            if mandatory_choice
                && super::repeated_graveyard_choice::current_candidates(self, object, chosen)
                    .is_some()
            {
                return Some(ObjectChoiceContext::RepeatedGraveyardChoice);
            }
            if mandatory_choice
                && matches(super::ordered_zone_move::current_candidates(
                    self, object, chosen,
                ))
            {
                return Some(ObjectChoiceContext::OrderedZoneMove);
            }
            if matches(super::combat_partition::current_candidates(
                self, object, chosen,
            )) {
                return Some(ObjectChoiceContext::DefenderPartition);
            }
            if mandatory_choice && matches(super::controlled_play::current_candidates(self, object))
            {
                return Some(ObjectChoiceContext::ControlledHandCardPlay);
            }
            if super::face_down_cast::current_choice(self, object)
                .is_some_and(|(_, expected)| same_candidate_set(&expected, candidates))
            {
                return Some(ObjectChoiceContext::FaceDownCreatureCast);
            }
            if matches(super::cascade::current_candidates(self, object)) {
                return Some(ObjectChoiceContext::CascadeCast);
            }
            if matches(super::delayed_free_cast::current_candidates(self, object)) {
                return Some(ObjectChoiceContext::SuspendCast);
            }
            if matches(super::miracle::current_candidates(self, object)) {
                return Some(ObjectChoiceContext::MiracleCast);
            }
            if matches(super::madness::current_candidates(self, object)) {
                return Some(ObjectChoiceContext::MadnessCast);
            }
            if matches(super::optional_destruction::current_candidates(
                self, object,
            )) && (mandatory_choice
                || super::optional_destruction::current_optional(self, object) == Some(true))
            {
                return Some(ObjectChoiceContext::OptionalDestruction);
            }
            if matches(super::copy_entry::current_candidates(self, object, chosen)) {
                return Some(ObjectChoiceContext::CopyEntry);
            }
            if chosen.is_empty()
                && !candidates.is_empty()
                && super::linked_exile_mana::current_choice(self.rules_query(), object)
                    .is_some_and(|(_, expected)| same_candidate_set(&expected, candidates))
            {
                return Some(ObjectChoiceContext::LinkedExileMana);
            }
            if mandatory_choice
                && matches(super::target_hand_search::current_candidates(
                    self, object, chosen,
                ))
            {
                return Some(ObjectChoiceContext::TargetHandToLibraryThenSearch);
            }
            if mandatory_choice
                && self
                    .current_untap_choice_candidates(object, chosen)
                    .is_some_and(|expected| same_candidate_set(&expected, candidates))
            {
                return Some(ObjectChoiceContext::Untap);
            }
        }
        let super::in_flight::InFlightSubject::SpecialAction(effect) = subject else {
            return None;
        };
        matches(super::random_block_assignment::current_candidates(
            self, effect, chosen,
        ))
        .then_some(ObjectChoiceContext::RandomBlockPile)
    }

    pub(super) fn validate_object_choice_in_flight(
        &self,
        in_flight: &super::in_flight::InFlightAction,
        candidates: &[ObjectId],
        chosen: &[ObjectId],
    ) -> bool {
        let Some(context) = self.object_choice_context(in_flight.subject, candidates, chosen, true)
        else {
            return false;
        };
        let decision_player = match context {
            ObjectChoiceContext::FaceDownCreatureCast => in_flight
                .subject
                .object_opt()
                .and_then(|object| super::face_down_cast::current_choice(self, object))
                .map(|(player, _)| player),
            ObjectChoiceContext::LinkedExileMana => in_flight
                .subject
                .object_opt()
                .and_then(|object| {
                    super::linked_exile_mana::current_choice(self.rules_query(), object)
                })
                .map(|(player, _)| player),
            ObjectChoiceContext::ResolutionObjectChoice => in_flight
                .subject
                .object_opt()
                .and_then(|object| {
                    super::resolution_object_choice::current_object_choice(self, object)
                })
                .map(|(player, _, _)| player),
            ObjectChoiceContext::UpkeepOpponentControl => in_flight
                .subject
                .object_opt()
                .and_then(|object| {
                    super::resolution_opponent_control::upkeep::creature_choice(self, object)
                })
                .map(|(player, _)| player),
            ObjectChoiceContext::AttackerPaymentOrder => {
                super::combat_target_payment::order::current_choice(
                    self,
                    in_flight.subject.object(),
                    chosen,
                )
                .map(|(player, _)| player)
            }
            ObjectChoiceContext::FirstWillingPaymentChoice => {
                super::destruction_life_payment::choice::current(
                    self,
                    in_flight.subject.object(),
                    chosen,
                )
                .map(|(player, _)| player)
            }
            ObjectChoiceContext::CipherEncode
            | ObjectChoiceContext::Bolster
            | ObjectChoiceContext::Amass => in_flight
                .subject
                .object_opt()
                .and_then(|object| self.rules_query().stack_spell(object))
                .map(|spell| spell.controller),
            ObjectChoiceContext::EvaluatedEntryCopy => {
                super::resolution_evaluation::entry_copy::current(self, in_flight.subject.object())
                    .map(|(player, _)| player)
            }
            ObjectChoiceContext::CopyEntry => in_flight
                .subject
                .object_opt()
                .and_then(|object| self.rules_query().stack_spell(object))
                .map(|spell| spell.controller),
            ObjectChoiceContext::CascadeCast => in_flight
                .subject
                .object_opt()
                .and_then(|object| super::cascade::decision_player(self, object)),
            ObjectChoiceContext::LibraryTopReorder => in_flight
                .subject
                .object_opt()
                .and_then(|object| super::library_top_reorder::decision_player(self, object)),
            ObjectChoiceContext::LibraryTopExile => in_flight
                .subject
                .object_opt()
                .and_then(|object| super::library_top_exile::decision_player(self, object)),
            ObjectChoiceContext::OrderedZoneMove => in_flight
                .subject
                .object_opt()
                .and_then(|object| super::ordered_zone_move::decision_player(self, object)),
            ObjectChoiceContext::RepeatedGraveyardChoice => in_flight
                .subject
                .object_opt()
                .and_then(|object| super::repeated_graveyard_choice::decision_player(self, object)),
            ObjectChoiceContext::DefenderPartition => in_flight
                .subject
                .object_opt()
                .and_then(|object| super::combat_partition::decision_player(self, object, chosen)),
            ObjectChoiceContext::ControlledHandCardPlay => in_flight
                .subject
                .object_opt()
                .and_then(|object| super::controlled_play::decision_player(self, object)),
            ObjectChoiceContext::PlotLibrary => in_flight
                .subject
                .object_opt()
                .and_then(|object| super::plot_library::decision_player(self, object)),
            ObjectChoiceContext::RandomBlockPile => match in_flight.subject {
                super::in_flight::InFlightSubject::SpecialAction(effect) => {
                    super::random_block_assignment::decision_player(self, effect)
                }
                _ => None,
            },
            ObjectChoiceContext::LegendRule => super::legend_rule::pending_anchor(self)
                .and_then(|anchor| super::legend_rule::current_choice(self, anchor))
                .map(|(player, _)| player),
            _ => Some(in_flight.decision_player),
        };
        decision_player == Some(in_flight.decision_player)
            && (chosen.is_empty()
                || matches!(
                    context,
                    ObjectChoiceContext::CloakSubset
                        | ObjectChoiceContext::AttackerPaymentOrder
                        | ObjectChoiceContext::FirstWillingPaymentChoice
                        | ObjectChoiceContext::Destruction
                        | ObjectChoiceContext::IgnoreAttachedRestrictions
                        | ObjectChoiceContext::LegendRule
                        | ObjectChoiceContext::LibraryTopReorder
                        | ObjectChoiceContext::LibraryTopExile
                        | ObjectChoiceContext::OrderedZoneMove
                        | ObjectChoiceContext::CopyEntry
                        | ObjectChoiceContext::RepeatedGraveyardChoice
                        | ObjectChoiceContext::DefenderPartition
                        | ObjectChoiceContext::RandomBlockPile
                        | ObjectChoiceContext::TargetHandToLibraryThenSearch
                        | ObjectChoiceContext::Untap
                        | ObjectChoiceContext::ResolutionPermanentSelection
                        | ObjectChoiceContext::ResolutionDiscard
                        | ObjectChoiceContext::Discard
                        | ObjectChoiceContext::RandomHandLifePayment
                        | ObjectChoiceContext::LibrarySearch
                ))
    }

    fn optional_attachment_choice_context(
        &self,
        object: ObjectId,
        candidates: &[ObjectId],
        mandatory: bool,
    ) -> Option<ObjectChoiceContext> {
        if super::optional_resolution::current_candidates(self, object).as_deref()
            == Some(candidates)
        {
            return Some(ObjectChoiceContext::Optional);
        }
        if super::optional_attachment::current_candidates(self, object).as_deref()
            == Some(candidates)
            && (mandatory || super::optional_attachment::optional(self, object))
        {
            return Some(ObjectChoiceContext::AttachmentReassignment);
        }
        None
    }

    pub(super) fn suspend_resolution_for_object_choice(
        &mut self,
        meta: MagicCommandMeta,
        stack_object: ObjectId,
        decision_player: PlayerId,
        candidates: Vec<ObjectId>,
    ) -> MagicOutcome {
        let in_flight = match self.in_flight.take() {
            Some(mut value) => {
                if let Err(error) = value.continue_resolution_object_choice(
                    stack_object,
                    decision_player,
                    candidates.clone(),
                ) {
                    self.in_flight = Some(value);
                    return faulted(error);
                }
                value
            }
            None => match super::in_flight::InFlightAction::for_resolution_object_choice(
                &self.state,
                meta,
                stack_object,
                decision_player,
                candidates.clone(),
            ) {
                Ok(value) => value,
                Err(error) => return faulted(error),
            },
        };
        let pending = PendingObjectChoiceDecision {
            id: in_flight.decision,
            player: decision_player,
            authority: self
                .decision_authority(decision_player)
                .expect("validated decision subject"),
            source: stack_object,
            expected_revision: in_flight.decision_revision,
            candidates,
        };
        self.in_flight = Some(in_flight);
        MagicOutcome::SuspendedObjectChoice(pending)
    }

    pub(super) fn suspend_spell_resolution_for_object_choice(
        &mut self,
        meta: MagicCommandMeta,
        stack_object: ObjectId,
        decision_player: PlayerId,
        candidates: Vec<ObjectId>,
    ) -> MagicOutcome {
        let in_flight = match super::in_flight::InFlightAction::for_spell_resolution_object_choice(
            &self.state,
            meta,
            stack_object,
            decision_player,
            candidates.clone(),
        ) {
            Ok(value) => value,
            Err(error) => return faulted(error),
        };
        let decision = in_flight.decision;
        let decision_revision = in_flight.decision_revision;
        self.in_flight = Some(in_flight);
        let pending = PendingObjectChoiceDecision {
            id: decision,
            player: decision_player,
            authority: self
                .decision_authority(decision_player)
                .expect("validated decision subject"),
            source: stack_object,
            expected_revision: decision_revision,
            candidates,
        };
        MagicOutcome::SuspendedObjectChoice(pending)
    }

    pub(super) fn resume_object_choice(
        &mut self,
        meta: MagicCommandMeta,
        command: MagicCommand,
    ) -> MagicOutcome {
        let (decision_id, decision_revision, object) = match &command {
            MagicCommand::ChooseObject {
                decision_id,
                decision_revision,
                object,
            } => (*decision_id, *decision_revision, Some(*object)),
            MagicCommand::DecisionCancellation {
                decision_id,
                decision_revision,
            } => (*decision_id, *decision_revision, None),
            _ => return faulted(EngineFault::DecisionRouting),
        };
        let (key, stored) = match self.stored_resume(meta, &command) {
            Ok(found) => found,
            Err(outcome) => return *outcome,
        };
        let stored = stored.clone();
        if let Err(code) = self.validate_meta(meta) {
            return rejected(code);
        }
        let Some(in_flight) = self.in_flight.as_ref() else {
            return rejected(CommandRejection::NoPendingDecision);
        };
        let super::in_flight::InFlightStage::ObjectChoice { candidates, chosen } = &in_flight.stage
        else {
            return rejected(CommandRejection::IllegalObjectDecision);
        };
        let chosen = chosen.clone();
        let subject = in_flight.subject;
        let context = self.object_choice_context(subject, candidates, &chosen, object.is_some());
        if !in_flight.matches_resume_meta(meta)
            || in_flight.decision_player != meta.player
            || in_flight.decision != decision_id
            || in_flight.decision_revision != decision_revision
            || in_flight.validate_fence_in(self).is_err()
            || (in_flight.evaluation.is_some() && self.validate_in_flight().is_err())
            || object.is_some_and(|object| !candidates.contains(&object))
            || context.is_none()
        {
            return rejected(CommandRejection::IllegalObjectDecision);
        }
        let context = context.expect("validated object-choice context");
        let suspended = self.in_flight.take();
        let mut continued = suspended
            .clone()
            .expect("validated in-flight object choice");
        let staged_transaction_meta = if continued.evaluation.is_some() {
            // A decision cursor fences the latest committed revision. Private
            // work and idempotency retain the original command's complete meta.
            Some(stored.meta)
        } else {
            matches!(
                context,
                ObjectChoiceContext::Bolster
                    | ObjectChoiceContext::Amass
                    | ObjectChoiceContext::StagedSpellSacrifice
                    | ObjectChoiceContext::StagedSpellObjectChoice
                    | ObjectChoiceContext::CopyEntry
                    | ObjectChoiceContext::Untap
            )
            .then_some(continued.meta)
        };
        // The answer command proves decision authority, but any boundary it
        // accepts remains part of the command that began resolution or untapping.
        // Commit staged boundaries under that retained transaction identity
        // so batches, idempotency, and the next continuation agree.
        let boundary_meta = staged_transaction_meta.unwrap_or(meta);
        // A discard payment whose plan asks for the order of two rules keeps
        // the chosen cards (rule 616.1).
        let discarded = (context == ObjectChoiceContext::ResolutionDiscard)
            .then(|| {
                let cards = chosen.iter().copied().chain(object).collect::<Vec<_>>();
                super::resolution_discard::answer(self.rules_query(), subject.object(), &cards)
            })
            .flatten();
        let outcome = self.finish_object_choice(
            boundary_meta,
            context,
            subject,
            object,
            &chosen,
            &mut continued,
        );
        let entry_target_suspended = context == ObjectChoiceContext::ResolutionObjectChoice
            && matches!(outcome, MagicOutcome::Suspended(_));
        let next_exile_play = context == ObjectChoiceContext::SuspendCast
            && matches!(
                outcome,
                MagicOutcome::SuspendedObjectChoice(_) | MagicOutcome::SuspendedBasicLandType(_)
            )
            && super::resolution_evaluation::draw_cast::repeats(self);
        if (outcome.accepted_boundary() || entry_target_suspended || next_exile_play)
            && let Some(transaction_meta) = staged_transaction_meta
            && let Some(next) = self.in_flight.as_mut()
        {
            // A committed staged boundary installs the next decision from the
            // command that answered the current choice. Keep the root
            // transaction's idempotency identity while retaining the new
            // revision fence installed by the boundary. The transaction
            // player can differ from the decision player (for example, the
            // opponent whose priority pass began resolution), so it must be
            // restored independently from `decision_player` as well.
            next.meta.actor = transaction_meta.actor;
            next.meta.command_id = transaction_meta.command_id;
            next.meta.player = transaction_meta.player;
            next.meta.origin = transaction_meta.origin;
            next.refresh_hash();
        }
        let resolution_choice_suspended = resolution_choice_suspended(context, &outcome);
        let entry_question_suspended =
            super::resolution_evaluation::entry_integer_pending(self) && !outcome.refused();
        // A committed boundary can also open a rules-owned decision of its own,
        // such as the legend-rule survivor choice. It is installed under the
        // answering actor, but its transaction still belongs to the command
        // that opened the first decision. Restore that root identity so
        // idempotency, checkpoint restore and replay find the same record.
        if (outcome.accepted_boundary()
            || entry_target_suspended
            || entry_question_suspended
            || (context == ObjectChoiceContext::Optional && resolution_choice_suspended))
            && staged_transaction_meta.is_none()
            && self.in_flight.as_ref().is_some_and(|next| {
                !self
                    .idempotency
                    .contains_key(&(next.meta.actor, next.meta.command_id))
            })
            && let Some(next) = self.in_flight.as_mut()
        {
            next.meta.actor = stored.meta.actor;
            next.meta.command_id = stored.meta.command_id;
            next.meta.player = stored.meta.player;
            next.meta.origin = stored.meta.origin;
            next.refresh_hash();
        }
        let asks_order =
            discarded.is_some() && matches!(outcome, MagicOutcome::SuspendedReplacement(_));
        let controlled_play_suspended = matches!(
            context,
            ObjectChoiceContext::ControlledHandCardPlay
                | ObjectChoiceContext::CascadeCast
                | ObjectChoiceContext::SuspendCast
                | ObjectChoiceContext::MadnessCast
                | ObjectChoiceContext::MiracleCast
        ) && matches!(
            outcome,
            MagicOutcome::Suspended(_)
                | MagicOutcome::SuspendedModes(_)
                | MagicOutcome::SuspendedVariables(_)
                | MagicOutcome::SuspendedPayment(_)
        );
        let attacker_payment_suspended = context == ObjectChoiceContext::AttackerPaymentOrder
            && matches!(outcome, MagicOutcome::SuspendedPayment(_));
        if asks_order {
            super::resolution_object_payment::keep(self, discarded.into_iter().collect());
        } else if super::entry_values::retain_origin(self, suspended.as_ref()) {
            // Prepared copy entry continues with the copied value declarations.
        } else if controlled_play_suspended || next_exile_play {
            // The instructed cast installed its own normal cast continuation.
        } else if context == ObjectChoiceContext::CopyEntry
            && self.in_flight.is_some()
            && !outcome.refused()
        {
            // The entry of the copy asks its own question (rule 614.12a).
        } else if resolution_choice_suspended || attacker_payment_suspended {
            // The selection continuation or its payment boundary is already installed.
        } else if entry_question_suspended {
            // The finished plan waits behind an entry question.
        } else if context == ObjectChoiceContext::Untap
            && matches!(outcome, MagicOutcome::SuspendedTapState(_))
        {
            // The optional-untap stage retains the same command and replacement history.
        } else if matches!(
            context,
            ObjectChoiceContext::IgnoreAttachedRestrictions
                | ObjectChoiceContext::AttackerPaymentOrder
                | ObjectChoiceContext::Untap
                | ObjectChoiceContext::LibraryTopReorder
                | ObjectChoiceContext::LibraryTopExile
                | ObjectChoiceContext::LibrarySearch
                | ObjectChoiceContext::OrderedZoneMove
                | ObjectChoiceContext::CopyEntry
                | ObjectChoiceContext::RepeatedGraveyardChoice
                | ObjectChoiceContext::DefenderPartition
                | ObjectChoiceContext::RandomBlockPile
                | ObjectChoiceContext::TargetHandToLibraryThenSearch
        ) && matches!(outcome, MagicOutcome::SuspendedObjectChoice(_))
        {
            self.in_flight = Some(continued);
        } else if !outcome.accepted_boundary() {
            self.in_flight = suspended;
        }
        self.record_resumed_outcome(key, meta, command, outcome)
    }

    fn finish_object_choice(
        &mut self,
        meta: MagicCommandMeta,
        context: ObjectChoiceContext,
        subject: super::in_flight::InFlightSubject,
        object: Option<ObjectId>,
        chosen: &[ObjectId],
        continued: &mut super::in_flight::InFlightAction,
    ) -> MagicOutcome {
        let stack_object = subject.object_opt();
        match context {
            ObjectChoiceContext::AttackerPaymentOrder => {
                super::combat_target_payment::order::finish_choice(
                    self,
                    subject.object(),
                    object.expect("mandatory attacker order choice"),
                    chosen,
                    continued,
                )
            }
            ObjectChoiceContext::FirstWillingPaymentChoice => {
                super::destruction_life_payment::choice::finish(
                    self,
                    subject.object(),
                    object.expect("mandatory first-willing choice"),
                    chosen,
                    continued,
                )
            }
            ObjectChoiceContext::IgnoreAttachedRestrictions => {
                super::attached_restriction_ignore::finish_choice(
                    self, meta, subject, object, chosen, continued,
                )
            }
            ObjectChoiceContext::Bolster => {
                super::bolster::finish_choice(self, meta, subject, object)
            }
            ObjectChoiceContext::Amass => super::amass::finish_spell(
                self,
                meta,
                stack_object.expect("amass spell source"),
                object.expect("mandatory Army choice"),
            ),
            ObjectChoiceContext::StagedSpellSacrifice => {
                super::resolution_staged_spell::finish_sacrifice(
                    self,
                    meta,
                    stack_object.expect("staged spell sacrifice source"),
                    object.expect("mandatory staged spell sacrifice"),
                )
            }
            ObjectChoiceContext::StagedSpellObjectChoice => {
                super::resolution_staged_spell::finish_object_choice(
                    self,
                    meta,
                    stack_object.expect("staged spell object-choice source"),
                    object,
                )
            }
            ObjectChoiceContext::ResolutionObjectChoice => {
                finish_resolution_object_choice(self, meta, subject.object(), object)
            }
            ObjectChoiceContext::Untap => self.finish_suspended_untap(
                meta,
                stack_object.expect("untap object choice source"),
                chosen,
                object.expect("mandatory untap choice"),
                continued,
            ),
            ObjectChoiceContext::Reassignment => self.finish_suspended_combat_reassignment(
                meta,
                stack_object.expect("reassignment source"),
                object,
            ),
            ObjectChoiceContext::Cleanup => super::marked_land::finish_suspended_cleanup(
                self,
                meta,
                stack_object.expect("cleanup source"),
                object.expect("mandatory marked-land choice"),
            ),
            ObjectChoiceContext::Discard => super::resolution_evaluation::resume_discard(
                self,
                meta,
                stack_object.expect("discard source"),
                object.expect("mandatory discard choice"),
                chosen,
                continued,
            ),
            ObjectChoiceContext::Destruction
            | ObjectChoiceContext::Blight
            | ObjectChoiceContext::CipherEncode
            | ObjectChoiceContext::Populate
            | ObjectChoiceContext::CloakSubset
            | ObjectChoiceContext::Prevention
            | ObjectChoiceContext::EvaluatedEntryCopy => {
                evaluated::finish(self, meta, context, stack_object, object, continued)
            }
            ObjectChoiceContext::Optional => super::optional_resolution::finish(
                self,
                meta,
                stack_object.expect("optional source"),
                object,
                continued,
            ),
            ObjectChoiceContext::ResolutionResourcePayment => {
                super::resolution_resource_payment::finish(
                    self,
                    meta,
                    stack_object.expect("life-payment source"),
                    object.is_some(),
                )
            }
            ObjectChoiceContext::RandomHandLifePayment => {
                finish_random_hand_life_choice(self, meta, stack_object, object, continued)
            }
            ObjectChoiceContext::ResolutionAntePayment => super::resolution_ante_payment::finish(
                self,
                meta,
                stack_object.expect("ante-payment source"),
                object.is_some(),
            ),
            ObjectChoiceContext::ResolutionPermanentSelection => {
                super::resolution_permanent_selection::finish(
                    self,
                    meta,
                    stack_object.expect("resolution-selection source"),
                    object,
                    chosen,
                    continued,
                )
            }
            ObjectChoiceContext::ResolutionDiscard => super::resolution_discard::finish(
                self,
                meta,
                stack_object.expect("resolution-discard source"),
                object,
                chosen,
                continued,
            ),
            ObjectChoiceContext::AttachmentReassignment => super::optional_attachment::finish(
                self,
                meta,
                stack_object.expect("attachment-reassignment source"),
                object,
            ),
            ObjectChoiceContext::LibraryTopReorder => super::library_top_reorder::finish_suspended(
                self,
                meta,
                stack_object.expect("library-reorder source"),
                object,
                chosen,
                continued,
            ),
            ObjectChoiceContext::LibraryTopExile => self.finish_library_exile_choice(
                meta,
                stack_object.expect("random-library source"),
                object.expect("mandatory random-library choice"),
                chosen,
                continued,
            ),
            ObjectChoiceContext::OrderedZoneMove | ObjectChoiceContext::RepeatedGraveyardChoice => {
                finish_ordered_zone_choice(self, meta, context, subject, object, chosen, continued)
            }
            ObjectChoiceContext::DefenderPartition => super::combat_partition::finish_choice(
                self,
                meta,
                stack_object.expect("defender-partition source"),
                object,
                chosen,
                continued,
            ),
            ObjectChoiceContext::RandomBlockPile => {
                self.finish_random_block_pile_choice(meta, subject, object, chosen, continued)
            }
            ObjectChoiceContext::ControlledHandCardPlay
            | ObjectChoiceContext::FaceDownCreatureCast
            | ObjectChoiceContext::CascadeCast
            | ObjectChoiceContext::SuspendCast => self.finish_casting_object_choice(
                meta,
                context,
                stack_object.expect("casting source"),
                object,
                continued,
            ),
            ObjectChoiceContext::MiracleCast | ObjectChoiceContext::MadnessCast => {
                self.finish_keyword_choice(meta, stack_object, object, context)
            }
            ObjectChoiceContext::OptionalDestruction => super::optional_destruction::finish(
                self,
                meta,
                stack_object.expect("permanent-choice source"),
                object,
            ),
            ObjectChoiceContext::CopyEntry => super::copy_entry::finish_suspended(
                self,
                meta,
                stack_object.expect("copy source"),
                object,
                chosen,
                continued,
            ),
            ObjectChoiceContext::LegendRule => super::legend_rule::finish(
                self,
                meta,
                object.expect("mandatory legend-rule survivor"),
                chosen,
                continued,
            ),
            ObjectChoiceContext::LibrarySearch => {
                self.finish_library_search_choice(meta, subject, object, chosen, continued)
            }
            ObjectChoiceContext::PlotLibrary | ObjectChoiceContext::LinkedExileMana => {
                exile::finish(self, meta, context, stack_object, object, continued)
            }
            ObjectChoiceContext::TargetHandToLibraryThenSearch => {
                super::target_hand_search::finish_hand_order(
                    self,
                    meta,
                    stack_object.expect("target-hand-search source"),
                    object.expect("mandatory target-hand-search choice"),
                    chosen,
                    continued,
                )
            }
            ObjectChoiceContext::Sacrifice => {
                self.finish_sacrifice_choice(meta, stack_object.expect("sacrifice source"), object)
            }
            ObjectChoiceContext::UpkeepOpponentControl => {
                super::resolution_opponent_control::upkeep::finish(
                    self,
                    meta,
                    stack_object.expect("upkeep ability"),
                    continued.decision_player,
                    object,
                )
            }
        }
    }

    fn finish_library_exile_choice(
        &mut self,
        meta: MagicCommandMeta,
        source: ObjectId,
        selected: ObjectId,
        chosen: &[ObjectId],
        continued: &mut super::in_flight::InFlightAction,
    ) -> MagicOutcome {
        let candidates = match &continued.stage {
            super::in_flight::InFlightStage::ObjectChoice { candidates, .. } => candidates.clone(),
            _ => return faulted(EngineFault::InvalidInFlightCursor),
        };
        super::library_top_exile::finish_suspended(
            self,
            meta,
            source,
            selected,
            &candidates,
            chosen,
            continued,
        )
    }

    fn finish_casting_object_choice(
        &mut self,
        meta: MagicCommandMeta,
        context: ObjectChoiceContext,
        stack_object: ObjectId,
        object: Option<ObjectId>,
        continued: &super::in_flight::InFlightAction,
    ) -> MagicOutcome {
        match context {
            ObjectChoiceContext::ControlledHandCardPlay => {
                super::controlled_play::finish_choice(self, meta, stack_object, object)
            }
            ObjectChoiceContext::FaceDownCreatureCast => {
                super::face_down_cast::finish(self, meta, stack_object, object)
            }
            ObjectChoiceContext::CascadeCast => {
                if continued.evaluation.is_some() {
                    self.in_flight = Some(continued.clone());
                }
                super::cascade::finish(self, meta, stack_object, object)
            }
            ObjectChoiceContext::SuspendCast => {
                self.in_flight = Some(continued.clone());
                super::delayed_free_cast::finish(self, meta, stack_object, object)
            }
            _ => unreachable!("casting choice context"),
        }
    }

    fn finish_random_block_pile_choice(
        &mut self,
        meta: MagicCommandMeta,
        subject: super::in_flight::InFlightSubject,
        object: Option<ObjectId>,
        chosen: &[ObjectId],
        continued: &mut super::in_flight::InFlightAction,
    ) -> MagicOutcome {
        let super::in_flight::InFlightSubject::SpecialAction(effect) = subject else {
            unreachable!("validated random block assignment effect")
        };
        super::random_block_assignment::finish_choice(self, meta, effect, object, chosen, continued)
    }

    pub(super) fn finish_sacrifice_choice(
        &mut self,
        meta: MagicCommandMeta,
        stack_object: ObjectId,
        object: Option<ObjectId>,
    ) -> MagicOutcome {
        let Some(object) = object else {
            return self.resolve_stack_ability_sacrifice_outcome(
                meta,
                stack_object,
                ResolutionSacrificeOutcome::Declined,
                None,
            );
        };
        let Some(owner) = self.owner(object) else {
            return faulted(EngineFault::CreatureOwner);
        };
        let request = ZoneChangeRequest::move_to(
            object,
            self.state.active_game_id(),
            self.location(ZoneKind::Graveyard, Some(owner)),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )
        .with_reason(crate::state::ZoneMoveReason::Sacrifice);
        self.resolve_stack_ability_sacrifice_outcome(
            meta,
            stack_object,
            ResolutionSacrificeOutcome::Sacrificed,
            Some(request),
        )
    }

    fn finish_library_search_choice(
        &mut self,
        meta: MagicCommandMeta,
        subject: super::in_flight::InFlightSubject,
        object: Option<ObjectId>,
        chosen: &[ObjectId],
        continued: &mut super::in_flight::InFlightAction,
    ) -> MagicOutcome {
        let stack_object = subject.object_opt().expect("search source");
        let Some(object) = object else {
            return super::library_search::finish_declined(self, meta, stack_object, chosen);
        };
        if self
            .rules_query()
            .resolution_ability(stack_object)
            .is_some()
        {
            super::library_search::finish_ability_suspended_with_cursor(
                self,
                meta,
                stack_object,
                object,
                chosen,
                continued,
            )
        } else {
            super::library_search::finish_suspended_with_cursor(
                self,
                meta,
                stack_object,
                object,
                chosen,
                continued,
            )
        }
    }

    pub(super) fn resolution_sacrifice_candidates(
        &self,
        ability: &crate::state::StackAbilityState,
        sacrifice: &ResolutionSacrificeDefinition,
    ) -> Option<Vec<ObjectId>> {
        self.rules_query()
            .resolution_sacrifice_candidates(ability, sacrifice)
    }

    pub(super) fn current_resolution_sacrifice_candidates(
        &self,
        stack_object: ObjectId,
    ) -> Option<Vec<ObjectId>> {
        let query = self.rules_query();
        let cursor = self.in_flight.as_ref()?;
        if cursor.address != query.address() {
            return None;
        }
        query.current_resolution_sacrifice_candidates(stack_object, cursor.decision_player)
    }

    pub(super) fn current_resolution_sacrifice_is_optional(&self, stack_object: ObjectId) -> bool {
        self.rules_query()
            .current_resolution_sacrifice_is_optional(stack_object)
    }
}

// An unordered decision offers a set of physical objects. Independent roots
// can assign IDs in another order without changing the legal choice.
pub(super) fn same_candidate_set(expected: &[ObjectId], offered: &[ObjectId]) -> bool {
    if expected.len() != offered.len() {
        return false;
    }
    let mut expected = expected.to_vec();
    let mut offered = offered.to_vec();
    expected.sort_unstable();
    offered.sort_unstable();
    expected == offered
}

fn finish_random_hand_life_choice(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    stack_object: Option<ObjectId>,
    object: Option<ObjectId>,
    continued: &mut super::in_flight::InFlightAction,
) -> MagicOutcome {
    super::resolution_evaluation::resume_random_hand_life(
        engine,
        meta,
        stack_object.expect("random-hand life source"),
        object.is_some(),
        continued,
    )
}

fn finish_ordered_zone_choice(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    context: ObjectChoiceContext,
    subject: super::in_flight::InFlightSubject,
    object: Option<ObjectId>,
    chosen: &[ObjectId],
    continued: &mut super::in_flight::InFlightAction,
) -> MagicOutcome {
    let stack_object = subject.object_opt().expect("ordered-zone choice source");
    let object = object.expect("mandatory ordered-zone choice");
    match context {
        ObjectChoiceContext::OrderedZoneMove => super::ordered_zone_move::finish_suspended(
            engine,
            meta,
            stack_object,
            object,
            chosen,
            continued,
        ),
        ObjectChoiceContext::RepeatedGraveyardChoice => {
            super::repeated_graveyard_choice::finish_suspended(
                engine,
                stack_object,
                object,
                chosen,
                continued,
            )
        }
        _ => unreachable!("ordered-zone choice context"),
    }
}

fn resolution_choice_suspended(context: ObjectChoiceContext, outcome: &MagicOutcome) -> bool {
    match context {
        ObjectChoiceContext::EvaluatedEntryCopy => matches!(
            outcome,
            MagicOutcome::SuspendedObjectChoice(_)
                | MagicOutcome::SuspendedObjectGroup(_)
                | MagicOutcome::SuspendedVariables(_)
                | MagicOutcome::Suspended(_)
                | MagicOutcome::SuspendedValueChoice(_)
        ),
        ObjectChoiceContext::LegendRule => matches!(
            outcome,
            MagicOutcome::SuspendedModes(_)
                | MagicOutcome::SuspendedObjectChoice(_)
                | MagicOutcome::SuspendedDiscardPlacement(_)
                | MagicOutcome::SuspendedReplacement(_)
                | MagicOutcome::SuspendedComponent(_)
                | MagicOutcome::SuspendedObjectGroup(_)
                | MagicOutcome::SuspendedDamageOrder(_)
        ),
        ObjectChoiceContext::Discard
        | ObjectChoiceContext::Blight
        | ObjectChoiceContext::Populate
        | ObjectChoiceContext::CloakSubset
        | ObjectChoiceContext::Prevention => matches!(
            outcome,
            MagicOutcome::SuspendedObjectChoice(_)
                | MagicOutcome::SuspendedDiscardPlacement(_)
                | MagicOutcome::SuspendedReplacement(_)
                | MagicOutcome::SuspendedComponent(_)
                | MagicOutcome::SuspendedObjectGroup(_)
                | MagicOutcome::SuspendedDamageOrder(_)
        ),
        ObjectChoiceContext::ResolutionObjectChoice => {
            matches!(
                outcome,
                MagicOutcome::SuspendedVariables(_) | MagicOutcome::Suspended(_)
            )
        }
        ObjectChoiceContext::ResolutionPermanentSelection
        | ObjectChoiceContext::Destruction
        | ObjectChoiceContext::FirstWillingPaymentChoice => {
            matches!(
                outcome,
                MagicOutcome::SuspendedObjectChoice(_) | MagicOutcome::SuspendedPayment(_)
            )
        }
        ObjectChoiceContext::Optional => matches!(
            outcome,
            MagicOutcome::Suspended(_)
                | MagicOutcome::SuspendedObjectGroup(_)
                | MagicOutcome::SuspendedObjectChoice(_)
                | MagicOutcome::SuspendedPayment(_)
                | MagicOutcome::SuspendedReplacement(_)
        ),
        ObjectChoiceContext::ResolutionDiscard => matches!(
            outcome,
            MagicOutcome::SuspendedObjectChoice(_) | MagicOutcome::SuspendedDamageOrder(_)
        ),
        ObjectChoiceContext::RepeatedGraveyardChoice => matches!(
            outcome,
            MagicOutcome::SuspendedObjectChoice(_) | MagicOutcome::SuspendedPayment(_)
        ),
        ObjectChoiceContext::RandomHandLifePayment => matches!(
            outcome,
            MagicOutcome::SuspendedObjectChoice(_)
                | MagicOutcome::SuspendedDiscardPlacement(_)
                | MagicOutcome::SuspendedReplacement(_)
                | MagicOutcome::SuspendedComponent(_)
                | MagicOutcome::SuspendedObjectGroup(_)
                | MagicOutcome::SuspendedDamageOrder(_)
        ),
        _ => false,
    }
}

pub(super) fn payment_object_choice_pending(engine: &MagicEngine, object: ObjectId) -> bool {
    super::combat_target_payment::order::pending_order(engine, object)
        || super::destruction_life_payment::choice::pending(engine, object)
}

/// Whether the pending choice offers a set of objects and no positions. The
/// view of the player and the recipient graph then both list the handles in
/// their own order, so that one rule makes the two lists equal.
pub(super) fn offers_a_set(
    engine: &MagicEngine,
    stack_object: ObjectId,
    chosen: &[ObjectId],
) -> bool {
    engine
        .in_flight
        .as_ref()
        .is_some_and(|cursor| cursor.evaluation.is_some())
        || super::resolution_object_choice::current_object_choice(engine, stack_object).is_some()
        || super::aura_reattachment::current_choice(engine, stack_object).is_some()
        || super::copy_entry::current_candidates(engine, stack_object, chosen).is_some()
        || super::linked_exile_mana::current_choice(engine.rules_query(), stack_object).is_some()
        || super::resolution_opponent_control::upkeep::creature_choice(engine, stack_object)
            .is_some()
        || super::target_hand_search::current_hand_choice(engine, stack_object, chosen).is_some()
        || payment_object_choice_pending(engine, stack_object)
        || engine.in_flight.as_ref().is_some_and(|cursor| {
            pays_from_a_set(engine, stack_object, chosen, cursor.decision_player)
        })
}

/// Whether the pending choice takes cards or permanents for a payment of the
/// resolving ability. Their owner lists them in the order of the objects,
/// which a rebuilt game does not share.
pub(super) fn pays_from_a_set(
    engine: &MagicEngine,
    stack_object: ObjectId,
    chosen: &[ObjectId],
    player: PlayerId,
) -> bool {
    let query = engine.rules_query();
    super::resolution_discard::current_candidates(query, stack_object, chosen).is_some()
        || super::resolution_permanent_selection::current_candidates(query, stack_object, chosen)
            .is_some()
        || query
            .current_resolution_sacrifice_candidates(stack_object, player)
            .is_some()
}
