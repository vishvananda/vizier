//! Printed costs selected by the spell's alternative-cost election.
use super::super::{MagicEngine, in_flight::InFlightSubject};
use crate::state::{
    LastKnownId, ObjectReference, ObjectRole, StackChoices, ZoneChangeRequest, ZoneKind,
};
use vizier_content_magic::{AdditionalCostDefinition, ManaColor, RevealedCard};
use vizier_core::{ObjectId, PlayerId};

impl MagicEngine {
    pub(in crate::game) fn additional_costs_for_subject(
        &self,
        subject: InFlightSubject,
        choices: &StackChoices,
    ) -> Option<Vec<AdditionalCostDefinition>> {
        if let InFlightSubject::Cast(object) = subject
            && choices.has_no_cost_elections()
            && choices.ordered_objects.is_empty()
            && self
                .in_flight
                .as_ref()
                .is_none_or(|cursor| cursor.cast_face.is_none())
            && let Some(face_info) = self.plain_hand_spell_info(None, object)
        {
            return face_info.spell_ability.is_some().then(Vec::new);
        }
        self.additional_costs_for_subject_slow(subject, choices)
    }

    #[cold]
    #[inline(never)]
    fn additional_costs_for_subject_slow(
        &self,
        subject: InFlightSubject,
        choices: &StackChoices,
    ) -> Option<Vec<AdditionalCostDefinition>> {
        // A resolving ability's payment states its own parts; the ability's
        // activation or casting costs are already paid.
        if let Some(parts) = super::composite::resolution_parts(self, subject) {
            return Some(parts.to_vec());
        }
        let ability = self.cost_ability_for_subject(subject, choices);
        let mut costs = ability
            .as_ref()
            .map(|ability| ability.additional_costs.clone())
            .unwrap_or_default();
        if self.pack.has_splice() && choices.extras.is_some() {
            super::super::splice::append_additional_costs(self, choices, &mut costs)?;
        }
        super::super::kicker_components::append(self, subject, choices, &mut costs);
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
                    card_types: Vec::new(),
                    count,
                    exclude_source: true,
                }]
            };
        }
        super::discard_x::expand(&mut costs, choices)?;
        super::counted::expand(&mut costs, choices)?;
        if let InFlightSubject::Cast(object) = subject
            && super::super::web_slinging::elected(self, object, choices)
        {
            costs.extend_from_slice(
                &super::super::web_slinging::ability(self, object)?.additional_costs,
            );
        }
        // A printed alternative cost that names objects or life (CR 118.9).
        if let InFlightSubject::Cast(object) = subject
            && super::super::surge::elected(self, object, choices)
            && let Some(alternative) = super::super::surge::ability(self, object)
        {
            costs.extend_from_slice(&alternative.additional_costs);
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
            && let Some((cost, count)) =
                super::super::graveyard_discard::selected_cost(self, object, owner)
        {
            costs.extend(std::iter::repeat_n(cost, count));
        }
        if let InFlightSubject::Cast(object) | InFlightSubject::CastBack(object) = subject {
            costs.extend(super::super::play_grant::offered_parts(self, object));
        }
        costs.extend_from_slice(super::super::offered_cost::added_costs(self, choices));
        if let InFlightSubject::Cast(object) | InFlightSubject::CastBack(object) = subject {
            costs.extend(super::super::play_permission::added_costs(
                self,
                object,
                matches!(subject, InFlightSubject::CastBack(_)),
                choices,
            ));
        }
        if let InFlightSubject::Cast(object) = subject
            && super::super::freerunning::elected(self, object, choices)
        {
            let face = self.pack.default_face(self.card_definition(object)?)?;
            face.freerunning_cost?;
            costs.extend_from_slice(&face.freerunning_additional_costs);
        }
        // The other parts of a flashback cost are paid with its mana.
        if let InFlightSubject::Cast(object) = subject
            && choices.offered.is_none()
            && let Some(face) = super::super::flashback::face(self, object)
        {
            let mut parts = face.flashback_additional_costs.clone();
            super::discard_x::expand(&mut parts, choices)?;
            super::counted::expand(&mut parts, choices)?;
            costs.append(&mut parts);
        }
        super::super::conspire::append_cost(self, subject, choices, &mut costs)?;
        super::super::replicate::append_parts(self, choices, &mut costs)?;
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
            costs.extend_from_slice(&super::super::emerge::additional_costs(
                self,
                subject.object(),
            )?);
        }
        let squad_exile = super::super::replicate::subject_exile_count(self, subject, choices)?;
        if squad_exile > 0 {
            costs.push(AdditionalCostDefinition::ExileCardsFromYourGraveyard {
                card_types: Vec::new(),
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
        if let Some(cost) = super::super::casting_branch::selected_cost(self, subject, choices) {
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
            && let Some(escape) = super::super::escape::elected(self, subject, owner, choices)
                .or_else(|| super::super::escape::definition(self, object, owner))
        {
            costs.push(AdditionalCostDefinition::ExileCardsFromYourGraveyard {
                card_types: Vec::new(),
                exclude_source: true,
                count: escape.exile_count,
            });
            return Some(costs);
        }
        super::super::graveyard_power_cast::append_cost(self, subject, choices, &mut costs)?;
        (ability.is_some() || !costs.is_empty()).then_some(costs)
    }

    pub(in crate::game) fn hand_exile_cost_matches(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
        color: Option<ManaColor>,
        object: ObjectId,
    ) -> bool {
        object != subject.object()
            && match color {
                Some(color) => {
                    self.colored_discard_cost_object_matches(player, color, false, object)
                }
                None => self
                    .objects_in(self.location(crate::state::ZoneKind::Hand, Some(player)))
                    .contains(&object),
            }
    }

    /// Whether the card's mana value is the announced X, where the cost
    /// states it (rule 107.3a).
    pub(super) fn hand_exile_value_matches(
        &self,
        mana_value_x: bool,
        object: ObjectId,
        choices: &StackChoices,
    ) -> bool {
        !mana_value_x
            || choices
                .variables
                .get(&crate::state::VariableId(0))
                .is_some_and(|value| self.hand_card_mana_value(object) == Some(value.get()))
    }

    pub(in crate::game) fn hand_card_mana_value(&self, object: ObjectId) -> Option<i64> {
        crate::game::evaluator::RuntimeQueries::object_mana_value(
            &self.rules_query(),
            &ObjectReference::Live(object),
        )
    }

    /// Whether this card in the payer's hand can be revealed for this cost
    /// (rule 701.20a). The spell being cast has left the hand.
    pub(super) fn revealed_cost_matches(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
        card: RevealedCard,
        object: ObjectId,
    ) -> bool {
        let in_hand = self.state.objects().get(object).is_some_and(|state| {
            state.location == self.location(ZoneKind::Hand, Some(player))
                && matches!(&state.role, ObjectRole::ZoneCard)
        });
        if let RevealedCard::Color(color) = card {
            return self.hand_exile_cost_matches(player, subject, Some(color), object);
        }
        object != subject.object() && in_hand && self.hand_card_is(card, object)
    }

    fn hand_card_has_x(&self, object: ObjectId) -> bool {
        let query = self.rules_query();
        let reference = ObjectReference::Live(object);
        self.state.objects().get(object).is_some_and(|state| {
            state
                .representation
                .card_like()
                .is_some_and(|card| query.object_mana_cost_contains_x(&reference, state, card))
        })
    }

    /// Whether the card in hand is of the revealed kind.
    fn hand_card_is(&self, card: RevealedCard, object: ObjectId) -> bool {
        let types = &self.pack.catalog().registries.card_types;
        let has_type = |name: &str, current: &crate::state::CurrentCharacteristics| {
            types
                .id_for(name)
                .is_some_and(|kind| current.type_line.card_types.contains(&kind))
        };
        match card {
            RevealedCard::Any => true,
            RevealedCard::ManaCostWithX => self.hand_card_has_x(object),
            RevealedCard::Color(_)
            | RevealedCard::Artifact
            | RevealedCard::Creature
            | RevealedCard::ColorlessCreature
            | RevealedCard::CreaturePowerAtLeast(_) => self
                .current_characteristics(object)
                .is_ok_and(|current| match card {
                    RevealedCard::Artifact => has_type("Artifact", &current),
                    RevealedCard::Creature => has_type("Creature", &current),
                    RevealedCard::ColorlessCreature => {
                        has_type("Creature", &current) && current.colors.bits() == 0
                    }
                    RevealedCard::CreaturePowerAtLeast(power) => {
                        has_type("Creature", &current)
                            && current
                                .power
                                .is_some_and(|found| found.get() >= i64::from(power))
                    }
                    RevealedCard::Color(_) | RevealedCard::ManaCostWithX | RevealedCard::Any => {
                        false
                    }
                }),
        }
    }

    pub(super) fn plan_hand_exile_cost(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
        color: Option<ManaColor>,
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
