//! Candidate mana sources for the current subject and its payment sequence.

use super::super::{MagicEngine, ManaAbilityActivation, in_flight::InFlightSubject};
use super::{assist, convoke, delve, improvise, nested_sacrifice, waterbend};
use vizier_core::PlayerId;

impl MagicEngine {
    pub(in crate::game) fn available_mana_abilities_for_subject(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
    ) -> Vec<ManaAbilityActivation> {
        self.mana_abilities_for_subject(player, subject, false, false)
    }

    pub(in crate::game) fn payment_mana_candidates(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
        include_sacrifices: bool,
    ) -> Vec<ManaAbilityActivation> {
        self.mana_abilities_for_subject(player, subject, include_sacrifices, true)
    }

    pub(in crate::game) fn current_payment_mana_candidates(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
    ) -> Vec<ManaAbilityActivation> {
        self.mana_abilities_for_subject(player, subject, true, false)
    }

    fn mana_abilities_for_subject(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
        include_sacrifices: bool,
        prospective: bool,
    ) -> Vec<ManaAbilityActivation> {
        let mut pending_mana = None;
        let (mut reserved, untap_source) = match subject {
            InFlightSubject::ActivatedAbility(activation) => {
                let cost = self
                    .ability_for_subject(subject)
                    .and_then(|ability| ability.activation.as_deref());
                if cost.is_some_and(|cost| cost.is_mana_ability) {
                    pending_mana = Some(activation);
                }
                let symbol = cost
                    .and_then(vizier_content_magic::ActivationDefinition::source_symbol_tap_state);
                match symbol {
                    Some(true) => (vec![activation.source], None),
                    Some(false) => (Vec::new(), Some(activation.source)),
                    None => (Vec::new(), None),
                }
            }
            InFlightSubject::CombatDeclaration => (
                super::super::combat_declaration_payment::reserved_sources(self),
                None,
            ),
            _ => (Vec::new(), None),
        };
        // A card that is being cast, or whose own ability is being activated
        // outside the battlefield, is not also a source that leaves for mana
        // (rules 601.2a and 602.2a).
        match subject {
            InFlightSubject::Cast(object) | InFlightSubject::CastBack(object) => {
                reserved.push(object);
            }
            InFlightSubject::ActivatedAbility(activation) => {
                if self.is_zone_card(activation.source) {
                    reserved.push(activation.source);
                }
            }
            InFlightSubject::PlayLand(_)
            | InFlightSubject::ResolutionAbility(_)
            | InFlightSubject::ResolutionSpell(_)
            | InFlightSubject::SpecialAction(_)
            | InFlightSubject::TurnUntap(_)
            | InFlightSubject::CombatDamage
            | InFlightSubject::CombatDamageAssignment
            | InFlightSubject::CombatDeclaration
            | InFlightSubject::ReturnEntry(_)
            | InFlightSubject::TurnBoundary
            | InFlightSubject::TriggerPlacement(_)
            | InFlightSubject::OpeningHand => {}
        }
        let available_sources = |sacrifice| match (prospective, sacrifice) {
            (true, _) => self.potential_counted_mana_abilities(player, sacrifice),
            (false, true) => self.mana_abilities_with_sacrifice_costs(player),
            (false, false) => self.structurally_available_mana_abilities(player),
        };
        let ordinary = available_sources(false);
        let sacrifices = if include_sacrifices && nested_sacrifice::supports_parent(subject) {
            available_sources(true)
        } else {
            Vec::new()
        };
        let mut available = ordinary
            .into_iter()
            .chain(sacrifices)
            .filter(|activation| !reserved.contains(&activation.source))
            .filter(|activation| {
                untap_source
                    .is_none_or(|source| self.mana_source_keeps_untap_cost(*activation, source))
            })
            .filter(|activation| {
                self.stack_objects().is_empty()
                    || super::super::controlled_play::mana_source_allowed(
                        self,
                        subject,
                        activation.source,
                    )
            })
            .collect::<Vec<_>>();
        // An ability cannot activate again to pay for its own activation
        // (605.3c), even by naming another color. Other abilities on the
        // same permanent remain eligible when the cost permits them.
        if let Some(pending) = pending_mana {
            available.retain(|candidate| {
                candidate.source != pending.source
                    || candidate.ability_ordinal != pending.ability_ordinal
            });
        }
        if self.in_flight.is_some() && assist::awaiting(self) {
            return available;
        }
        let has_effects = !self.state.effects().is_empty();
        if self.pack.has_convoke() || has_effects {
            available.extend(convoke::available(self, player, subject));
        }
        if self.pack.has_delve() || has_effects {
            available.extend(delve::available(self, player, subject));
        }
        if self.pack.has_improvise() || has_effects {
            available.extend(improvise::available(self, player, subject));
        }
        if self.pack.has_waterbend() || self.in_flight.is_some() {
            available.extend(
                waterbend::available(self, player, subject)
                    .into_iter()
                    .filter(|source| !reserved.contains(&source.source)),
            );
        }
        available
    }
}
