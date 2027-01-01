#![forbid(clippy::wildcard_enum_match_arm)]
//! Object-group decision projection.

use vizier_core::{ObjectId, PlayerId};

use super::super::{
    MagicEngine, ObjectGroupChoiceKind, ViewerProjection, VisibleObjectGroupDecision,
    VisibleObjectGroupSelection, fractional_resource_sequence, resolution_evaluation,
    resource_equalization, target_hand_search,
};
use crate::game::in_flight::{InFlightStage, InFlightSubject};
use vizier_rules::ResourcePaymentKind;

impl MagicEngine {
    /// Whether the live object-group decision offers a separate decline.
    #[doc(hidden)]
    #[must_use]
    pub fn pending_object_group_can_cancel(&self) -> bool {
        let Some(cursor) = self.in_flight.as_ref() else {
            return false;
        };
        let InFlightStage::ObjectGroupChoice { kind, minimum, .. } = &cursor.stage else {
            return false;
        };
        match kind {
            ObjectGroupChoiceKind::SacrificePermanents => {
                *minimum == 0 && super::super::any_player_sacrifice_damage::is_pending(self)
            }
            ObjectGroupChoiceKind::CostPayment => {
                !super::super::entry_exile::is_pending(self)
                    && !super::super::resolution_evaluation::devour::pending(self)
                    && !matches!(
                        cursor.subject,
                        InFlightSubject::ResolutionAbility(object)
                            if super::super::resolution_object_payment::mandatory(self.rules_query(), object)
                    )
            }
            ObjectGroupChoiceKind::MiracleReveal
            | ObjectGroupChoiceKind::CleanupDiscard
            | ObjectGroupChoiceKind::LibrarySelection
            | ObjectGroupChoiceKind::OpeningHandBottom
            | ObjectGroupChoiceKind::CoordinatedLandSelection
            | ObjectGroupChoiceKind::PutPermanentFromHand
            | ObjectGroupChoiceKind::PhaseOutSubset
            | ObjectGroupChoiceKind::CommanderReturn
            | ObjectGroupChoiceKind::FaceUpHost
            | ObjectGroupChoiceKind::PlayerOrPlaneswalker
            | ObjectGroupChoiceKind::RevealHandCards => false,
        }
    }

    #[cold]
    #[inline(never)]
    pub(super) fn project_object_group(
        &self,
        viewer: PlayerId,
        projection: &mut ViewerProjection,
    ) -> Option<VisibleObjectGroupDecision> {
        let in_flight = self
            .in_flight
            .as_ref()
            .filter(|cursor| cursor.address == self.rules_query().address())?;
        let InFlightStage::ObjectGroupChoice {
            kind,
            minimum,
            maximum,
            ordered,
            candidates,
            ..
        } = &in_flight.stage
        else {
            return None;
        };
        let authority = self.decision_authority(in_flight.decision_player)?;
        let spell = match in_flight.subject {
            InFlightSubject::ResolutionSpell(object)
            | InFlightSubject::ResolutionAbility(object) => Some(object),
            InFlightSubject::Cast(_)
            | InFlightSubject::CastBack(_)
            | InFlightSubject::ActivatedAbility(_)
            | InFlightSubject::PlayLand(_)
            | InFlightSubject::SpecialAction(_)
            | InFlightSubject::TurnUntap(_)
            | InFlightSubject::CombatDamage
            | InFlightSubject::CombatDamageAssignment
            | InFlightSubject::CombatDeclaration
            | InFlightSubject::ReturnEntry(_)
            | InFlightSubject::TurnBoundary
            | InFlightSubject::TriggerPlacement(_)
            | InFlightSubject::OpeningHand => None,
        };
        let prior_selections = spell
            .and_then(|object| {
                resource_equalization::prior_public_selections(self, object)
                    .or_else(|| fractional_resource_sequence::prior_public_selections(self, object))
            })
            .or_else(|| {
                (resolution_evaluation::resource_payment::pending_kind(self)
                    == Some(ResourcePaymentKind::SacrificeArtifactCreatureAndLand))
                .then(|| {
                    in_flight
                        .object_group_selections
                        .iter()
                        .map(|selection| (in_flight.decision_player, selection.objects.clone()))
                        .collect()
                })
            })
            .unwrap_or_default();
        (authority == viewer).then(|| VisibleObjectGroupDecision {
            id: in_flight.decision,
            revision: in_flight.decision_revision,
            subject: in_flight.decision_player,
            authority,
            cancelable: self.pending_object_group_can_cancel(),
            prompt: if *kind == ObjectGroupChoiceKind::CostPayment
                && let Some(object) = spell
                && let Some(payment) =
                    super::super::collect_evidence::payment(self.rules_query(), object)
            {
                payment.prompt()
            } else {
                resolution_evaluation::public_library_piles::group_prompt(self)
                    .unwrap_or_else(|| self.object_group_prompt(*kind, spell))
                    .to_owned()
            },
            kind: *kind,
            minimum: *minimum,
            maximum: *maximum,
            ordered: *ordered,
            mulligan_again_available: (*kind == ObjectGroupChoiceKind::OpeningHandBottom).then(
                || {
                    self.active_game().players[&in_flight.decision_player]
                        .opening_hand
                        .can_mulligan()
                },
            ),
            candidates: {
                let mut handles = candidates
                    .iter()
                    .map(|object| projection.handle(*object))
                    .collect::<Vec<_>>();
                if *kind == ObjectGroupChoiceKind::OpeningHandBottom
                    || *kind == ObjectGroupChoiceKind::CommanderReturn
                    || *kind == ObjectGroupChoiceKind::FaceUpHost
                    || (*kind == ObjectGroupChoiceKind::PutPermanentFromHand && *ordered)
                    || resolution_evaluation::sorts_candidate_handles(self, *ordered)
                {
                    handles.sort_unstable();
                }
                handles
            },
            prior_selections: prior_selections
                .into_iter()
                .map(|(player, objects)| VisibleObjectGroupSelection {
                    player,
                    objects: objects
                        .into_iter()
                        .map(|object| projection.handle(object))
                        .collect(),
                })
                .collect(),
        })
    }

    /// The wire decision vocabulary has one hand-to-elsewhere kind, so a spell
    /// that moves the chosen cards somewhere other than a graveyard names its
    /// own destination here.
    pub(super) fn object_group_prompt(
        &self,
        kind: ObjectGroupChoiceKind,
        spell: Option<ObjectId>,
    ) -> &'static str {
        match kind {
            ObjectGroupChoiceKind::CleanupDiscard => {
                if resolution_evaluation::pending_explore(self) {
                    "Put the explored card into your graveyard?"
                } else if resolution_evaluation::pending_library_top(self) {
                    "Put cards on top of your library, top to bottom"
                } else {
                    "Choose cards to discard"
                }
            }
            ObjectGroupChoiceKind::SacrificePermanents
                if super::super::any_player_sacrifice_damage::is_pending(self) =>
            {
                if self.pending_object_group_can_cancel() {
                    "Choose permanents to sacrifice, choose none to take damage, or decline"
                } else {
                    "Choose a destruction replacement"
                }
            }
            ObjectGroupChoiceKind::SacrificePermanents
                if resolution_evaluation::resource_payment::pending_kind(self)
                    == Some(ResourcePaymentKind::DiscardCard) =>
            {
                "Choose a card to discard"
            }
            ObjectGroupChoiceKind::SacrificePermanents
                if resolution_evaluation::resource_payment::pending_kind(self)
                    == Some(ResourcePaymentKind::SacrificeArtifactCreatureAndLand) =>
            {
                "Choose one permanent for the sacrifice"
            }
            ObjectGroupChoiceKind::SacrificePermanents => "Choose permanents to sacrifice",
            ObjectGroupChoiceKind::LibrarySelection
                if spell.is_some_and(|object| {
                    resolution_evaluation::optional_equipment::host(self, object).is_some()
                }) =>
            {
                "Choose an Equipment to attach to the target creature, or choose none"
            }
            ObjectGroupChoiceKind::LibrarySelection
                if spell.is_some_and(|object| {
                    resolution_evaluation::object_selection::optional_attachment(self, object)
                }) =>
            {
                "Choose a land to attach this Aura to, or choose none"
            }
            ObjectGroupChoiceKind::LibrarySelection
                if resolution_evaluation::piles::separating(self) =>
            {
                "Choose the objects of the first pile; the rest form the second"
            }
            ObjectGroupChoiceKind::LibrarySelection
                if resolution_evaluation::players_selection::orders(self) =>
            {
                if resolution_evaluation::players_selection::orders_graveyard(self) {
                    "Order your cards for your graveyard, top card first"
                } else {
                    resolution_evaluation::players_selection::edge_prompt(self).unwrap_or(
                        "Order your cards for your library, from the end of the library inward",
                    )
                }
            }
            ObjectGroupChoiceKind::LibrarySelection
                if resolution_evaluation::players_selection::pending(self) =>
            {
                "Choose your objects"
            }
            ObjectGroupChoiceKind::LibrarySelection
                if resolution_evaluation::pending_basic_land_search(self) =>
            {
                "Choose a basic land card to put onto the battlefield"
            }
            ObjectGroupChoiceKind::LibrarySelection
                if resolution_evaluation::pending_private_hand_card_move(self) =>
            {
                "Choose a permanent card to put onto the battlefield"
            }
            ObjectGroupChoiceKind::LibrarySelection
                if resolution_evaluation::pending_region_card_move(self) =>
            {
                "You may put a land card from your graveyard on top of your library"
            }
            ObjectGroupChoiceKind::LibrarySelection if target_hand_search::pending(self) => {
                "Choose cards to put into that player's hand"
            }
            ObjectGroupChoiceKind::LibrarySelection
                if spell.is_some_and(|object| {
                    super::super::resolution_object_set_choice::pending_library_order(self, object)
                }) =>
            {
                "Order the selected cards for library placement"
            }
            ObjectGroupChoiceKind::LibrarySelection
                if let Some((owner, _)) = spell.and_then(|object| {
                    resolution_evaluation::object_selection::current_library_choice(self, object)
                }) && self
                    .in_flight
                    .as_ref()
                    .is_some_and(|cursor| cursor.decision_player != owner) =>
            {
                "Choose matching cards from the searched library"
            }
            ObjectGroupChoiceKind::LibrarySelection
                if spell.is_some_and(|object| {
                    resolution_evaluation::object_selection::current_library_choice(self, object)
                        .is_some()
                        || super::super::resolution_object_set_choice::selects_from_library(
                            self, object,
                        )
                }) =>
            {
                "Choose matching cards from your library, or choose none"
            }
            ObjectGroupChoiceKind::LibrarySelection
                if super::super::resolution_object_set_choice::pending(self) =>
            {
                "Choose any number of cards to reveal"
            }
            ObjectGroupChoiceKind::LibrarySelection => "Choose a card to draw",
            ObjectGroupChoiceKind::CostPayment
                if spell.is_some_and(|object| {
                    super::super::resolution_card_payment::offers(self.rules_query(), object)
                }) =>
            {
                "Choose cards to pay the cost"
            }
            ObjectGroupChoiceKind::CostPayment => "Choose permanents to pay the cost",
            ObjectGroupChoiceKind::OpeningHandBottom => {
                "Put cards on the bottom of your library, top to bottom"
            }
            ObjectGroupChoiceKind::CoordinatedLandSelection
                if spell.is_some_and(|object| {
                    super::super::destruction_life_payment::allocation::is_spell(self, object)
                }) =>
            {
                "Choose lands to pay life for"
            }
            ObjectGroupChoiceKind::CoordinatedLandSelection => "Choose creatures or Plains",
            ObjectGroupChoiceKind::PutPermanentFromHand => {
                "Choose a permanent card to put onto the battlefield"
            }
            ObjectGroupChoiceKind::MiracleReveal
                if super::super::miracle::draw::offers_permanents(self) =>
            {
                "Choose what to reveal the drawn card for"
            }
            ObjectGroupChoiceKind::MiracleReveal => "Reveal this card for miracle",
            ObjectGroupChoiceKind::RevealHandCards => "Reveal matching cards from your hand",
            ObjectGroupChoiceKind::PhaseOutSubset => "Choose any number of targets to phase out",
            ObjectGroupChoiceKind::FaceUpHost => "Choose a creature to attach this to",
            ObjectGroupChoiceKind::PlayerOrPlaneswalker => {
                "Choose a planeswalker to take the damage, or choose none to damage its controller"
            }
            // CR 903.9b: the commander has not moved yet.
            ObjectGroupChoiceKind::CommanderReturn
                if crate::game::commander_redirect::pending_choice(self).is_some() =>
            {
                "Choose commanders to put into the command zone instead"
            }
            ObjectGroupChoiceKind::CommanderReturn => {
                "Choose commanders to return to the command zone"
            }
        }
    }
}
