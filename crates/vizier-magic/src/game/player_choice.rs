use super::in_flight::PlayerChoicePurpose;
use vizier_core::{ObjectId, PlayerId};

use super::command::{faulted, rejected};
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    PendingTargetDecision, PendingTargetGroup, Target, TargetSelection,
};

const PLAYER_CHOICE_GROUP: u32 = 0;

impl super::query::RulesQuery<'_> {
    pub(super) fn resolution_opponents(&self, controller: PlayerId) -> Vec<PlayerId> {
        self.participating_players()
            .into_iter()
            .filter(|player| self.players_are_opponents(controller, *player))
            .collect()
    }

    pub(super) fn current_resolution_opponent_choice(
        &self,
        object: ObjectId,
    ) -> Option<(PlayerId, Vec<PlayerId>)> {
        let stack = &self.active_flow().stack;
        if !self.is_resolving_object(object)
            && (stack.resolving.is_some() || self.stack_objects().last() != Some(&object))
        {
            return None;
        }
        let ability = self.resolution_ability(object)?;
        if super::resolution_opponent_control::supports(*self, &ability) {
            return super::resolution_opponent_control::choice(*self, &ability);
        }
        if super::resolution_opponent_control::upkeep::supports(*self, &ability) {
            return super::resolution_opponent_control::upkeep::opponent_choice(*self, object);
        }
        self.current_sacrifice_opponent_choice(object, &ability)
    }
}

impl MagicEngine {
    pub(super) fn suspend_resolution_for_player_choice(
        &mut self,
        meta: MagicCommandMeta,
        stack_object: ObjectId,
        decision_player: PlayerId,
        candidates: &[PlayerId],
    ) -> MagicOutcome {
        let in_flight = match self.in_flight.take() {
            Some(mut value) => {
                if let Err(error) = value.continue_resolution_player_choice(
                    stack_object,
                    decision_player,
                    candidates.to_vec(),
                ) {
                    self.in_flight = Some(value);
                    return faulted(error);
                }
                value
            }
            None => match super::in_flight::InFlightAction::for_resolution_player_choice(
                &self.state,
                meta,
                stack_object,
                decision_player,
                candidates.to_vec(),
            ) {
                Ok(value) => value,
                Err(error) => return faulted(error),
            },
        };
        let pending = PendingTargetDecision {
            id: in_flight.decision,
            player: decision_player,
            authority: self
                .decision_authority(decision_player)
                .expect("validated decision subject"),
            spell: stack_object,
            expected_revision: in_flight.decision_revision,
            groups: vec![pending_group(candidates)],
        };
        self.in_flight = Some(in_flight);
        MagicOutcome::Suspended(pending)
    }

    pub(super) fn resume_player_choice(
        &mut self,
        meta: MagicCommandMeta,
        command: MagicCommand,
    ) -> MagicOutcome {
        let MagicCommand::ChooseTargets {
            decision_id,
            decision_revision,
            groups,
        } = &command
        else {
            return faulted(EngineFault::DecisionRouting);
        };
        let (key, _) = match self.stored_resume(meta, &command) {
            Ok(found) => found,
            Err(outcome) => return *outcome,
        };
        if let Err(code) = self.validate_meta(meta) {
            return rejected(code);
        }
        let Some(in_flight) = self.in_flight.as_ref() else {
            return rejected(CommandRejection::NoPendingDecision);
        };
        let super::in_flight::InFlightStage::PlayerChoice {
            candidates,
            purpose,
        } = &in_flight.stage
        else {
            return rejected(CommandRejection::IllegalTargetDecision);
        };
        let subject = in_flight.subject;
        let purpose = purpose.clone();
        if let PlayerChoicePurpose::Gift(mut choices) = purpose {
            let Some(gift) = super::gift::election(groups, candidates) else {
                return rejected(CommandRejection::IllegalTargetDecision);
            };
            if !in_flight.matches_resume_meta(meta)
                || in_flight.decision_player != meta.player
                || in_flight.decision != *decision_id
                || in_flight.decision_revision != *decision_revision
                || in_flight.validate_fence_in(self).is_err()
                || self.validate_target_authority_in_flight(in_flight).is_err()
            {
                return rejected(CommandRejection::IllegalTargetDecision);
            }
            choices.gift = gift;
            let (object, back) = match subject {
                super::in_flight::InFlightSubject::Cast(object) => (object, false),
                super::in_flight::InFlightSubject::CastBack(object) => (object, true),
                _ => return faulted(EngineFault::DecisionRouting),
            };
            let outcome = self.begin_cast_selected_face(meta, object, back, choices, false);
            return self.record_resumed_outcome(key, meta, command, outcome);
        }
        let Some(selected) = selected_player(groups) else {
            return rejected(CommandRejection::IllegalTargetDecision);
        };
        if !in_flight.matches_resume_meta(meta)
            || in_flight.decision_player != meta.player
            || in_flight.decision != *decision_id
            || in_flight.decision_revision != *decision_revision
            || in_flight.validate_fence_in(self).is_err()
            || self.validate_target_authority_in_flight(in_flight).is_err()
            || !candidates.contains(&selected)
        {
            return rejected(CommandRejection::IllegalTargetDecision);
        }
        if subject == super::in_flight::InFlightSubject::TurnBoundary {
            let Some(choice) = super::battle::protector_choice(&self.state, self.rules_query())
            else {
                return faulted(EngineFault::DecisionRouting);
            };
            let record = match super::battle::protector_record(&self.state, choice.battle, selected)
            {
                Ok(record) => record,
                Err(fault) => return faulted(fault),
            };
            let suspended = self.in_flight.take();
            let outcome = self.commit(
                meta,
                crate::state::RulesSource::Rule(super::state_based::STATE_BASED_RULE),
                vec![record],
            );
            if outcome.refused() {
                self.in_flight = suspended;
            }
            return self.record_resumed_outcome(key, meta, command, outcome);
        }
        if let PlayerChoicePurpose::CostRecipient(mut choices) = purpose {
            choices.set_cost_recipient(Some(selected));
            let outcome = self.suspend_subject_for_payment(meta, subject, &choices);
            return self.record_resumed_outcome(key, meta, command, outcome);
        }
        if let PlayerChoicePurpose::ModeChooser(_) = purpose {
            let outcome = self.suspend_modes_chosen_by(meta, subject, Some(selected));
            return self.record_resumed_outcome(key, meta, command, outcome);
        }
        if purpose == PlayerChoicePurpose::Clash {
            let cursor = in_flight.clone();
            let outcome =
                super::resolution_evaluation::clash::resume_opponent(self, &cursor, selected);
            return self.record_resumed_outcome(key, meta, command, outcome);
        }
        if super::resolution_evaluation::public_library_piles::current(self).is_some() {
            let cursor = in_flight.clone();
            let outcome = super::resolution_evaluation::public_library_piles::resume_opponent(
                self, &cursor, selected,
            );
            return self.record_resumed_outcome(key, meta, command, outcome);
        }
        if let PlayerChoicePurpose::ResolutionNumber(choices) = purpose {
            let outcome = super::resolution_number_player::resume(self, selected, choices);
            if matches!(outcome, MagicOutcome::SuspendedVariables(_)) {
                return self.record_resumed_outcome(key, meta, command, outcome);
            }
            return outcome;
        }
        if let PlayerChoicePurpose::TargetChooser(target_choices) = purpose {
            let all_groups =
                self.legal_target_groups_for_subject_with_choices(subject, &target_choices);
            let groups = self.target_groups_with_chooser(
                subject,
                &target_choices,
                &all_groups,
                vizier_content_magic::TargetChooser::OpponentChosenByAbilityController,
                Some(selected),
            );
            if groups.is_empty() {
                return rejected(CommandRejection::IllegalTargetDecision);
            }
            let mut suspended = self.in_flight.take().expect("target chooser transaction");
            if let Err(error) =
                suspended.begin_targets_for_player(selected, groups.clone(), target_choices)
            {
                self.in_flight = Some(suspended);
                return faulted(error);
            }
            let pending = PendingTargetDecision {
                id: suspended.decision,
                player: selected,
                authority: self
                    .decision_authority(selected)
                    .expect("validated decision subject"),
                spell: subject.object(),
                expected_revision: suspended.decision_revision,
                groups,
            };
            self.in_flight = Some(suspended);
            let outcome = MagicOutcome::Suspended(pending);
            let outcome = self.record_resumed_outcome(key, meta, command, outcome);
            return outcome;
        }
        let suspended = self.in_flight.clone();
        let outcome = self.finish_player_choice(meta, subject, selected);
        if outcome.refused() {
            self.in_flight = suspended;
        }
        self.record_resumed_outcome(key, meta, command, outcome)
    }

    pub(super) fn current_resolution_opponent_choice(
        &self,
        object: ObjectId,
    ) -> Option<(PlayerId, Vec<PlayerId>)> {
        self.rules_query()
            .current_resolution_opponent_choice(object)
    }

    fn finish_resolution_opponent_choice(
        &mut self,
        meta: MagicCommandMeta,
        object: ObjectId,
        opponent: PlayerId,
    ) -> MagicOutcome {
        let query = self.rules_query();
        if !query
            .current_resolution_opponent_choice(object)
            .is_some_and(|(_, opponents)| opponents.contains(&opponent))
        {
            return faulted(EngineFault::TriggerPlayer);
        }
        let Some(ability) = query.resolution_ability(object) else {
            return faulted(EngineFault::StackObject);
        };
        if super::resolution_opponent_control::supports(query, &ability) {
            return super::resolution_opponent_control::finish(self, meta, object, Some(opponent));
        }
        if super::resolution_opponent_control::upkeep::supports(query, &ability) {
            return super::resolution_opponent_control::upkeep::select_opponent(
                self, meta, object, opponent,
            );
        }
        let candidates = match query.sacrifice_opponent_choice_candidates(&ability) {
            Ok(candidates) => candidates,
            Err(fault) => return faulted(fault),
        };
        self.suspend_resolution_for_object_choice(meta, object, opponent, candidates)
    }

    pub(super) fn current_player_choice(
        &self,
        subject: super::in_flight::InFlightSubject,
    ) -> Option<(PlayerId, Vec<PlayerId>)> {
        match subject {
            super::in_flight::InFlightSubject::ResolutionAbility(object) => {
                self.current_resolution_opponent_choice(object)
            }
            _ => None,
        }
    }

    fn finish_player_choice(
        &mut self,
        meta: MagicCommandMeta,
        subject: super::in_flight::InFlightSubject,
        selected: PlayerId,
    ) -> MagicOutcome {
        match subject {
            super::in_flight::InFlightSubject::ResolutionAbility(object) => {
                self.finish_resolution_opponent_choice(meta, object, selected)
            }
            _ => faulted(EngineFault::DecisionRouting),
        }
    }
}

pub(super) fn pending_group(candidates: &[PlayerId]) -> PendingTargetGroup {
    PendingTargetGroup {
        id: PLAYER_CHOICE_GROUP,
        minimum: 1,
        maximum: 1,
        ordered: false,
        allow_repeated: false,
        candidate_partitions: Vec::new(),
        relations: Vec::new(),
        legal_targets: candidates.iter().copied().map(Target::Player).collect(),
    }
}

pub(super) fn selected_player(groups: &[TargetSelection]) -> Option<PlayerId> {
    let [selection] = groups else {
        return None;
    };
    let [Target::Player(player)] = selection.targets.as_slice() else {
        return None;
    };
    (selection.group_id == PLAYER_CHOICE_GROUP && selection.divisions.is_empty()).then_some(*player)
}
