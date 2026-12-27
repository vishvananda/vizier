//! "Put three cards from your graveyard on the bottom of your library" and
//! "put this card from your graveyard on the bottom of your library" as a
//! cost (rules 118.3, 401.4 and 601.2h). The payer chooses the cards, and
//! the order of the choice is their order in the library. Work: one pass over
//! the graveyard of the payer.
use super::super::in_flight::InFlightSubject;
use super::{MagicEngine, ObjectId, ObjectReference, PlayerId, StackChoices, sacrifice};
use crate::state::{ObjectRole, RegionPlacement, ZoneChangeRequest, ZoneKind};

impl MagicEngine {
    /// Whether the cost can name the card: a card in the payer's graveyard,
    /// and with `source` the card that has the ability.
    pub(super) fn library_bottom_cost_matches(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
        source: bool,
        object: ObjectId,
    ) -> bool {
        (!source || object == subject.object())
            && self
                .objects_in(self.location(ZoneKind::Graveyard, Some(player)))
                .contains(&object)
    }

    /// The cards that can fill the next place of the cost.
    pub(super) fn library_bottom_cost_candidates(
        &self,
        player: PlayerId,
        (count, source): (u16, bool),
        choices: &StackChoices,
    ) -> Vec<ObjectId> {
        // The source pays without a choice.
        if source || choices.ordered_objects.len() >= usize::from(count) {
            return Vec::new();
        }
        self.objects_in(self.location(ZoneKind::Graveyard, Some(player)))
            .iter()
            .copied()
            .filter(|object| {
                !choices
                    .ordered_objects
                    .contains(&ObjectReference::Live(*object))
            })
            .collect()
    }

    /// Whether the chosen cards pay the cost: each in the graveyard, and no
    /// card twice. The source pays without a choice.
    pub(super) fn library_bottom_cost_satisfied(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
        (count, source): (u16, bool),
        chosen: &[ObjectReference],
    ) -> bool {
        if source {
            return chosen.is_empty()
                && self.library_bottom_cost_matches(player, subject, true, subject.object());
        }
        chosen.len() == usize::from(count)
            && chosen.iter().enumerate().all(|(index, reference)| {
                let ObjectReference::Live(object) = reference else {
                    return false;
                };
                !chosen[..index].contains(reference)
                    && self.library_bottom_cost_matches(player, subject, source, *object)
            })
    }

    pub(super) fn library_bottom_cost_move(
        &self,
        object: ObjectId,
        owner: PlayerId,
    ) -> ZoneChangeRequest {
        ZoneChangeRequest::move_to(
            object,
            self.state.active_game_id(),
            self.location(ZoneKind::Library, Some(owner)),
            RegionPlacement::Bottom,
            ObjectRole::ZoneCard,
        )
    }

    /// The moves of the chosen cards. They go to a hidden zone and no effect
    /// refers to them, so the ability keeps no reference to them (rule
    /// 401.2).
    pub(super) fn append_library_bottom_cost(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
        cost: (u16, bool),
        chosen: &[ObjectReference],
        plan: &mut sacrifice::PlanContext<'_>,
    ) -> Option<()> {
        self.library_bottom_cost_satisfied(player, subject, cost, chosen)
            .then_some(())?;
        if cost.1 {
            plan.requests.push(vec![
                self.library_bottom_cost_move(subject.object(), player),
            ]);
        }
        for reference in chosen {
            let ObjectReference::Live(object) = reference else {
                return None;
            };
            plan.requests
                .push(vec![self.library_bottom_cost_move(*object, player)]);
        }
        plan.locked_choices.ordered_objects.drain(..chosen.len());
        Some(())
    }
}
