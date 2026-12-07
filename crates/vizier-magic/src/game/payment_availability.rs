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
        let (reserved, untap_source) = match subject {
            InFlightSubject::ActivatedAbility(activation) => {
                let symbol = self
                    .ability_for_subject(subject)
                    .and_then(|ability| ability.activation.as_deref())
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
                super::super::controlled_play::mana_source_allowed(self, subject, activation.source)
            })
            .collect::<Vec<_>>();
        if assist::awaiting(self) {
            return available;
        }
        available.extend(convoke::available(self, player, subject));
        available.extend(delve::available(self, player, subject));
        available.extend(improvise::available(self, player, subject));
        available.extend(
            waterbend::available(self, player, subject)
                .into_iter()
                .filter(|source| !reserved.contains(&source.source)),
        );
        available
    }
}
