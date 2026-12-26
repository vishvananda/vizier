//! Announcement of the gift additional cost precedes modes and targets.
use super::command::{faulted, rejected};
use super::in_flight::{InFlightAction, InFlightSubject, PlayerChoicePurpose};
use super::{
    CommandRejection, EngineFault, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    PendingTargetDecision, Target, TargetSelection,
};
use crate::state::{GiftPromise, StackChoices};
use vizier_core::PlayerId;

pub(super) fn choices(gift: GiftPromise) -> StackChoices {
    StackChoices {
        gift,
        ..StackChoices::default()
    }
}

pub(super) fn pending(cursor: &InFlightAction) -> bool {
    matches!(
        cursor.stage,
        super::in_flight::InFlightStage::PlayerChoice {
            purpose: PlayerChoicePurpose::Gift(_),
            ..
        }
    )
}

pub(super) fn can_cancel(engine: &MagicEngine, cursor: &InFlightAction) -> bool {
    pending(cursor)
        && matches!(
            cursor.subject,
            InFlightSubject::Cast(_) | InFlightSubject::CastBack(_)
        )
        && cursor.decision_player == cursor.meta.player
        && !super::controlled_play::is_instructed_cast(engine, cursor.subject)
}

pub(super) fn cancel(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    command: MagicCommand,
) -> MagicOutcome {
    let MagicCommand::DecisionCancellation {
        decision_id,
        decision_revision,
    } = command
    else {
        return faulted(EngineFault::DecisionRouting);
    };
    let (key, _) = match engine.stored_resume(meta, &command) {
        Ok(found) => found,
        Err(outcome) => return *outcome,
    };
    if let Err(reason) = engine.validate_meta(meta) {
        return rejected(reason);
    }
    if !engine.in_flight.as_ref().is_some_and(|cursor| {
        can_cancel(engine, cursor)
            && cursor.matches_resume_meta(meta)
            && cursor.decision_player == meta.player
            && cursor.decision == decision_id
            && cursor.decision_revision == decision_revision
            && cursor.validate_fence_in(engine).is_ok()
            && engine.validate_target_authority_in_flight(cursor).is_ok()
    }) {
        return rejected(CommandRejection::IllegalTargetDecision);
    }
    let outcome =
        super::resolution_evaluation::exile_play::cancel_cast(engine).unwrap_or_else(|| {
            engine.in_flight = None;
            MagicOutcome::DecisionAborted
        });
    engine.record_resumed_outcome(key, meta, command, outcome)
}

impl MagicEngine {
    pub(super) fn gift_cast_has_target_completion(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
        retained: &StackChoices,
    ) -> Option<bool> {
        if retained.gift != GiftPromise::Unannounced {
            return None;
        }
        let face = match subject {
            InFlightSubject::Cast(object) => self.selected_spell_face(object),
            InFlightSubject::CastBack(object) => {
                self.pack.cast_back_face(self.card_definition(object)?)
            }
            _ => return None,
        }?;
        self.pack.catalog().face(face)?.gift?;
        let completes = |promise| {
            let mut choices = retained.clone();
            choices.gift = promise;
            if !super::casting_branch::elected(self, subject, &mut choices)
                && self
                    .ability_for_subject(subject)
                    .is_some_and(|ability| ability.mode_choice.is_some())
            {
                self.modal_ability_has_completion_with_choices(subject, &choices)
            } else {
                super::actions::target_groups_have_completion(
                    &self.legal_target_groups_for_subject_with_choices(subject, &choices),
                )
            }
        };
        Some(
            completes(GiftPromise::Declined)
                || self
                    .gift_opponents(player)
                    .into_iter()
                    .any(|opponent| completes(GiftPromise::Promised(opponent))),
        )
    }

    #[must_use]
    pub fn pending_gift_decision(&self) -> Option<super::PendingTargetDecision> {
        self.in_flight.as_ref().filter(|cursor| pending(cursor))?;
        self.pending_target_decision()
    }
    pub(super) fn gift_opponents(&self, player: PlayerId) -> Vec<PlayerId> {
        self.participating_players()
            .into_iter()
            .filter(|other| self.rules_query().players_are_opponents(player, *other))
            .collect()
    }

    pub(super) fn suspend_gift_for_modes(
        &mut self,
        meta: MagicCommandMeta,
        subject: InFlightSubject,
        gift: GiftPromise,
    ) -> MagicOutcome {
        let outcome = self.suspend_subject_for_modes(meta, subject);
        if let Some(cursor) = self.in_flight.as_mut()
            && let super::in_flight::InFlightStage::Modes { gift: retained, .. } = &mut cursor.stage
        {
            *retained = gift;
            cursor.refresh_hash();
        }
        outcome
    }

    pub(super) fn suspend_gift_for_variables(
        &mut self,
        meta: MagicCommandMeta,
        subject: InFlightSubject,
        elected: &StackChoices,
    ) -> MagicOutcome {
        let outcome = self.suspend_cast_subject_for_variables(meta, subject);
        if let Some(cursor) = self.in_flight.as_mut()
            && let super::in_flight::InFlightStage::Variables { choices, .. } = &mut cursor.stage
        {
            choices.gift = elected.gift;
            choices.modes.clone_from(&elected.modes);
            choices.waiver_declined = elected.waiver_declined;
            cursor.refresh_hash();
        }
        outcome
    }

    pub(super) fn begin_gift(
        &mut self,
        meta: MagicCommandMeta,
        subject: InFlightSubject,
        choices: &StackChoices,
    ) -> Option<MagicOutcome> {
        if choices.gift != GiftPromise::Unannounced {
            return None;
        }
        let face = match subject {
            InFlightSubject::CastBack(object) => {
                self.pack.modal_back_face(self.card_definition(object)?)
            }
            _ => self.selected_spell_face(subject.object()),
        }?;
        self.pack.catalog().face(face)?.gift?;
        let candidates = self.gift_opponents(meta.player);
        let in_flight = match InFlightAction::for_player_choice(
            &self.state,
            meta,
            subject,
            meta.player,
            candidates.clone(),
            PlayerChoicePurpose::Gift(choices.clone()),
        ) {
            Ok(value) => value,
            Err(error) => return Some(super::command::faulted(error)),
        };
        let mut group = super::player_choice::pending_group(&candidates);
        group.minimum = 0;
        let pending = PendingTargetDecision {
            id: in_flight.decision,
            player: meta.player,
            authority: self
                .decision_authority(meta.player)
                .expect("validated caster"),
            spell: subject.object(),
            expected_revision: in_flight.decision_revision,
            groups: vec![group],
        };
        self.in_flight = Some(in_flight);
        Some(MagicOutcome::Suspended(pending))
    }
}

pub(super) fn election(groups: &[TargetSelection], candidates: &[PlayerId]) -> Option<GiftPromise> {
    let [selection] = groups else {
        return None;
    };
    if selection.group_id != 0 || !selection.divisions.is_empty() {
        return None;
    }
    match selection.targets.as_slice() {
        [] => Some(GiftPromise::Declined),
        [Target::Player(player)] if candidates.contains(player) => {
            Some(GiftPromise::Promised(*player))
        }
        _ => None,
    }
}

#[cfg(test)]
#[path = "gift_continuation_tests.rs"]
pub(super) mod continuation_tests;

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::game::{
        MagicCommand,
        test_support::{Driver, engine_with_card_source_and_opening, object_in},
    };
    use crate::state::ZoneKind;
    use vizier_core::MatchId;

    pub(in crate::game) fn promise_is_optional_nontarget_and_persists_through_resolution() {
        const SUBJECT: &str = "00000000-0000-4000-8000-000000009174";
        let source = serde_json::json!({ "oracle_id": SUBJECT, "name": "Generic Offering", "layout": "normal", "type_line": "Instant", "mana_cost": "{0}", "oracle_text": "Gift a card\nYou gain 2 life." });
        for promised in [false, true] {
            let mut engine = engine_with_card_source_and_opening(
                MatchId([0x74; 16]),
                &source.to_string(),
                &[SUBJECT; 4],
                &[SUBJECT; 4],
                1,
            );
            let mut driver = Driver::new();
            let subject = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SUBJECT);
            let outcome = driver.submit(
                &mut engine,
                PlayerId(1),
                MagicCommand::CastSpell { object: subject },
                String::new(),
            );
            let MagicOutcome::Suspended(decision) = outcome else {
                panic!("{outcome:?}");
            };
            assert_eq!(decision.groups[0].minimum, 0);
            assert_eq!(
                decision.groups[0].legal_targets,
                vec![Target::Player(PlayerId(2))]
            );
            driver.checkpoint(&engine);
            driver.commit(
                &mut engine,
                PlayerId(1),
                MagicCommand::ChooseTargets {
                    decision_id: decision.id,
                    decision_revision: decision.expected_revision,
                    groups: vec![TargetSelection {
                        group_id: 0,
                        targets: if promised {
                            vec![Target::Player(PlayerId(2))]
                        } else {
                            Vec::new()
                        },
                        divisions: Vec::new(),
                    }],
                },
            );
            driver.checkpoint(&engine);
            driver.pass_window(&mut engine);
            assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 22);
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(2))))
                    .len(),
                if promised { 2 } else { 1 }
            );
        }
    }
}
