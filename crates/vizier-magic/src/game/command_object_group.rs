//! Route object-group answers to their canonical rule owner.
use super::{MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome};

impl MagicEngine {
    pub(super) fn resume_object_group(
        &mut self,
        meta: MagicCommandMeta,
        command: MagicCommand,
    ) -> MagicOutcome {
        if super::face_up_choice::pending(self) {
            return super::face_up_choice::resume(self, meta, command);
        }
        if super::commander_redirect::pending_choice(self).is_some() {
            return super::commander_redirect::resume(self, meta, command);
        }
        if super::commander_return::pending(self) {
            return super::commander_return::resume(self, meta, command);
        }
        if super::resolution_object_set_choice::pending(self) {
            return super::resolution_object_set_choice::resume(self, meta, command);
        }
        if super::miracle::draw::pending(self)
            && self
                .in_flight
                .as_ref()
                .is_some_and(|c| c.subject == super::in_flight::InFlightSubject::TurnBoundary)
        {
            return super::miracle::draw::resume_turn(self, meta, command);
        }
        if super::collect_evidence_cast::pending(self) {
            return super::collect_evidence_cast::resume_group(self, meta, command);
        }
        if super::resolution_evaluation::pending_object_group(self) {
            return super::resolution_evaluation::resume_object_group(self, meta, command);
        }
        if self
            .in_flight
            .as_ref()
            .is_some_and(|cursor| cursor.subject == super::in_flight::InFlightSubject::OpeningHand)
        {
            return super::mulligan_choice::resume(self, meta, command);
        }
        if super::enlist_attack::pending(self) {
            return super::enlist_attack::resume(self, meta, command);
        }
        if super::exert_attack::pending(self) {
            return super::exert_attack::resume(self, meta, command);
        }
        let combat_attack_choice = self
            .in_flight
            .as_ref()
            .is_some_and(|in_flight| super::combat_attack_payment::is_pending(self, in_flight));
        if combat_attack_choice {
            return super::combat_attack_payment::resume(self, meta, command);
        }
        let library_selection = self.in_flight.as_ref().is_some_and(|in_flight| {
            matches!(
                in_flight.stage,
                super::in_flight::InFlightStage::ObjectGroupChoice {
                    kind: super::ObjectGroupChoiceKind::LibrarySelection,
                    ..
                }
            )
        });
        if super::target_hand_search::pending(self) {
            return super::target_hand_search::resume_search(self, meta, command);
        }
        if library_selection {
            return super::draw_selection_replacement::resume(self, meta, command);
        }
        if super::draw_choose_cards_pay_life::pending(self) {
            return super::draw_choose_cards_pay_life::resume(self, meta, &command);
        }
        let chosen_hand_discard = self.in_flight.as_ref().is_some_and(|in_flight| {
            matches!(
                in_flight.stage,
                super::in_flight::InFlightStage::ObjectGroupChoice {
                    kind: super::ObjectGroupChoiceKind::CleanupDiscard,
                    ..
                }
            ) && matches!(
                in_flight.subject,
                super::in_flight::InFlightSubject::ResolutionSpell(object)
                    | super::in_flight::InFlightSubject::ResolutionAbility(object)
                    if super::chosen_hand_discard::current_choice(self, object).is_some()
            )
        });
        if chosen_hand_discard {
            return super::chosen_hand_discard::resume(self, meta, command);
        }
        let fractional_resources = self.in_flight.as_ref().is_some_and(|in_flight| {
            matches!(
                in_flight.subject,
                super::in_flight::InFlightSubject::ResolutionSpell(object)
                    if super::fractional_resource_sequence::is_spell(self, object)
            )
        });
        if fractional_resources {
            return super::fractional_resource_sequence::resume(self, meta, command);
        }
        if self.in_flight.as_ref().is_some_and(|cursor| {
            matches!(cursor.subject, super::in_flight::InFlightSubject::ResolutionSpell(object)
                if super::destruction_life_payment::allocation::is_spell(self, object))
        }) {
            return super::destruction_life_payment::allocation::resume(self, meta, command);
        }
        let each_player_discard = self.in_flight.as_ref().is_some_and(|in_flight| {
            matches!(
                in_flight.subject,
                super::in_flight::InFlightSubject::ResolutionSpell(object)
                    if super::each_player_discard_up_to_damage::is_spell(self, object)
            )
        });
        if each_player_discard {
            return super::each_player_discard_up_to_damage::resume(self, meta, command);
        }
        if super::each_player_put_permanent::is_pending(self) {
            return super::each_player_put_permanent::resume(self, meta, command);
        }
        let balance_choice = self.in_flight.as_ref().is_some_and(|in_flight| {
            matches!(
                in_flight.subject,
                super::in_flight::InFlightSubject::ResolutionSpell(object)
                    if super::resource_equalization::is_spell(self, object)
            )
        });
        if balance_choice {
            return super::resource_equalization::resume(self, meta, command);
        }
        if super::any_player_sacrifice_damage::is_pending(self) {
            return super::any_player_sacrifice_damage::resume(self, meta, command);
        }
        let forced_sacrifice_choice = self.in_flight.as_ref().is_some_and(|in_flight| {
            matches!(
                in_flight.stage,
                super::in_flight::InFlightStage::ObjectGroupChoice {
                    kind: super::ObjectGroupChoiceKind::SacrificePermanents,
                    ..
                }
            )
        });
        if forced_sacrifice_choice {
            super::forced_sacrifice::resume(self, meta, command)
        } else {
            super::hand_size::resume(self, meta, command)
        }
    }
}
