//! Printed costs selected by the spell's alternative-cost election.
use super::super::{MagicEngine, in_flight::InFlightSubject};
use crate::state::{LastKnownId, ObjectReference, StackChoices, ZoneChangeRequest};
use vizier_content_magic::{AdditionalCostDefinition, ManaColor};
use vizier_core::{ObjectId, PlayerId};

impl MagicEngine {
    pub(in crate::game) fn additional_costs_for_subject(
        &self,
        subject: InFlightSubject,
        choices: &StackChoices,
    ) -> Option<Vec<AdditionalCostDefinition>> {
        let ability = self.cost_ability_for_subject(subject, choices);
        let mut costs = ability
            .as_ref()
            .map(|ability| ability.additional_costs.clone())
            .unwrap_or_default();
        super::super::splice::append_additional_costs(self, choices, &mut costs)?;
        if matches!(subject, InFlightSubject::ActivatedAbility(_)) {
            costs.retain(|cost| !matches!(cost, AdditionalCostDefinition::ForecastReveal { .. }));
        }
        if costs == [AdditionalCostDefinition::ExileXCardsFromYourGraveyard] {
            let count = choices.variables.get(&crate::state::VariableId(0))?.get();
            let count = u16::try_from(count).ok()?;
            costs = if count == 0 {
                Vec::new()
            } else {
                vec![AdditionalCostDefinition::ExileCardsFromYourGraveyard {
                    count,
                    exclude_source: true,
                }]
            };
        }
        if let InFlightSubject::Cast(object) = subject
            && super::super::web_slinging::elected(self, object, choices)
        {
            costs.extend_from_slice(
                &super::super::web_slinging::ability(self, object)?.additional_costs,
            );
        }
        if let InFlightSubject::Cast(object) = subject
            && (choices.blitzed == crate::state::BlitzCost::Paid
                || super::super::blitz::selected(self, object))
        {
            costs.extend_from_slice(&super::super::blitz::ability(self, object)?.additional_costs);
            return Some(costs);
        }
        if let InFlightSubject::Cast(object) = subject
            && let Some(owner) = self.owner(object)
            && let Some(cost) = super::super::graveyard_discard::selected_cost(self, object, owner)
        {
            costs.push(cost);
        }
        super::super::conspire::append_cost(self, subject, choices, &mut costs)?;
        if choices.teamwork_paid.is_paid() {
            costs.push(AdditionalCostDefinition::TapCreaturesTotalPower {
                minimum_power: super::super::teamwork::threshold(self, subject)?,
                exclude_source: false,
            });
        }
        if choices.casualty_paid.is_paid() {
            let cost = super::super::casualty::cost_for_subject(self, subject)?;
            costs.push(cost.additional(self, choices)?);
        }
        if choices.emerged.is_paid() {
            costs.extend_from_slice(
                &super::super::emerge::ability(self, subject.object())?.additional_costs,
            );
        }
        let squad_exile = super::super::replicate::subject_exile_count(self, subject, choices)?;
        if squad_exile > 0 {
            costs.push(AdditionalCostDefinition::ExileCardsFromYourGraveyard {
                exclude_source: true,
                count: squad_exile,
            });
            return Some(costs);
        }
        if choices.bargained.is_paid() {
            super::super::bargain::available(self, subject).then_some(())?;
            costs.push(AdditionalCostDefinition::SacrificeArtifactEnchantmentOrToken);
            return Some(costs);
        }
        if let Some(choice) = self
            .ability_for_subject(subject)
            .and_then(|ability| ability.mode_choice.as_ref())
        {
            super::super::escalate::append_costs(choice, choices, &mut costs);
        }
        if let Some(cost) = super::super::entwine::selected_cost(self, subject, choices) {
            costs.extend_from_slice(&cost.additional_costs);
        }
        if let InFlightSubject::Cast(object) = subject
            && (choices.sneak.is_some() || super::super::sneak::selected(self, object))
        {
            super::super::sneak::cost_id(self, object)?;
            costs.push(AdditionalCostDefinition::ReturnUnblockedAttacker);
            return Some(costs);
        }
        if choices.evoked && matches!(subject, InFlightSubject::Cast(_)) {
            let face = self
                .pack
                .default_face(self.card_definition(subject.object())?)?;
            face.evoke_cost?;
            costs.extend_from_slice(&face.evoke_additional_costs);
            return Some(costs);
        }
        if let InFlightSubject::Cast(object) = subject
            && let Some(owner) = self.owner(object)
            && let Some(escape) = super::super::escape::definition(self, object, owner)
        {
            costs.push(AdditionalCostDefinition::ExileCardsFromYourGraveyard {
                exclude_source: true,
                count: escape.exile_count,
            });
            return Some(costs);
        }
        super::super::graveyard_power_cast::append_cost(self, subject, choices, &mut costs)?;
        (ability.is_some() || !costs.is_empty()).then_some(costs)
    }

    pub(super) fn hand_exile_cost_matches(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
        color: ManaColor,
        object: ObjectId,
    ) -> bool {
        object != subject.object()
            && self.colored_discard_cost_object_matches(player, color, false, object)
    }

    pub(super) fn plan_hand_exile_cost(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
        color: ManaColor,
        selected: &[ObjectReference],
        preceding_zone_changes: usize,
    ) -> Option<(ZoneChangeRequest, LastKnownId)> {
        let [ObjectReference::Live(object)] = selected else {
            return None;
        };
        if !self.hand_exile_cost_matches(player, subject, color, *object) {
            return None;
        }
        let index = self
            .state
            .last_known
            .len()
            .checked_add(preceding_zone_changes)?;
        Some((
            self.additional_cost_exile_move(*object),
            LastKnownId::from_index(u32::try_from(index).ok()?),
        ))
    }
}
