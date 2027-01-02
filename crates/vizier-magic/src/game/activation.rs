use super::activation_timing::ConditionCheck;
use super::additional_cost::evidence;
#[path = "activation_cost_mana_sources.rs"]
mod cost_mana_sources;
#[path = "activation_face_down_morph.rs"]
mod face_down_morph;
#[path = "activation_forecast_source.rs"]
mod forecast_source;
#[path = "activation_grant_origin.rs"]
pub(in crate::game) mod grant_origin;
pub(in crate::game) use grant_origin::needs_origin as needs_grant_origin;
pub(in crate::game) use grant_origin::token_text_uses_grant;
pub(super) use grant_origin::tracking as activation_grant;
#[path = "activation_room.rs"]
mod room;
use crate::state::MagicCost as _;
use vizier_content_magic::{ActivationAuthority, ActivationManaCost};

use super::command::{BoundaryPlan, faulted, rejected};
use super::mana::spend_mana;
use super::{
    AbilityActivation, CommandRejection, EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome,
    ManaAbilityActivation,
};
use crate::state::{
    AbilityInstanceId, DesignationKindId, DesignationOccurrenceId, DesignationState, DiscardCause,
    Duration, LastKnownId, LockedCost, MagicEventKind, ManaRequirement, ManaUnit, ObjectReference,
    ObjectRole, RegionPlacement, RulesSource, StackAbilityKind, StackAbilityState, StackChoices,
    TargetRef, TurnIdRef, TypedValue, ZoneChangeRequest, ZoneKind, ZoneMoveReason,
};

pub(super) const ACTIVATION_MARKER: DesignationKindId = DesignationKindId(2);
pub(super) const GRANTED_ACTIVATION_MARKER: DesignationKindId = DesignationKindId(32);

include!("activation_phyrexian_payment.rs");

#[cfg(test)]
pub(super) fn activation_count(
    engine: &MagicEngine,
    source: &ObjectReference,
    ability: vizier_content_magic::AbilityDefId,
) -> u32 {
    engine.rules_query().activation_count(source, ability)
}

fn ability_disposes_source(ability: &vizier_content_magic::AbilityDefinition) -> bool {
    ability
        .activation
        .as_ref()
        .is_some_and(|activation| activation.source_disposition.leaves_battlefield())
}

impl MagicEngine {
    pub(super) fn effective_activated_abilities(
        &self,
        source: vizier_core::ObjectId,
    ) -> Option<Vec<(u32, &vizier_content_magic::AbilityDefinition)>> {
        let state = self.state.active_object(source)?;
        if matches!(state.role, ObjectRole::Emblem { .. })
            && let Some(emblem) =
                crate::state::emblem::retained_metadata(self.pack.catalog(), state)
        {
            return self.emblem_activated_abilities(&emblem, source);
        }
        let zone = match self.source_ability_zone(source)? {
            ZoneKind::Battlefield => vizier_content_magic::AbilityZone::Battlefield,
            ZoneKind::Graveyard => vizier_content_magic::AbilityZone::Graveyard,
            ZoneKind::Library => vizier_content_magic::AbilityZone::Library,
            ZoneKind::Hand => vizier_content_magic::AbilityZone::Hand,
            ZoneKind::Stack => vizier_content_magic::AbilityZone::Stack,
            ZoneKind::Exile => vizier_content_magic::AbilityZone::Exile,
            ZoneKind::Command => vizier_content_magic::AbilityZone::Command,
            ZoneKind::Ante => vizier_content_magic::AbilityZone::Ante,
        };
        if let Some((face, _)) = self.rules_query().plain_static_free_face(source)
            && self
                .pack
                .face_spell_info(face.id)
                .is_some_and(|info| info.has_distinct_printed_ordinals)
        {
            let fast: Vec<_> = face
                .abilities
                .iter()
                .filter_map(|id| self.pack.catalog().ability(*id))
                .filter(|ability| {
                    ability.kind == vizier_content_magic::AbilityKind::Activated
                        && ability.active_zones.zones.contains(&zone)
                        && ability.activation.as_ref().is_some_and(|activation| {
                            !activation.is_mana_ability
                                || mana_ability_needs_activation(self.pack.catalog(), ability)
                        })
                        && ability.programs.resolution.is_some()
                })
                .map(|ability| (ability.ordinal, ability))
                .collect();
            if crate::state::verifying_memos() {
                let intrinsic = super::effective_ability_identity::intrinsic_ability_ids(
                    self.pack.catalog(),
                    &self.state.active_object(source)?.representation,
                )?;
                let current = self.current_characteristics_shared(source).ok()?;
                let mut slow = self.activated_abilities_from_characteristics_in_zone(
                    &current, zone, &intrinsic, source,
                )?;
                slow.extend(self.face_down_morph_activated_abilities(source, zone));
                assert_eq!(
                    fast.iter().map(|(o, a)| (*o, a.id)).collect::<Vec<_>>(),
                    slow.iter().map(|(o, a)| (*o, a.id)).collect::<Vec<_>>(),
                    "fast static-free effective_activated_abilities disagreed"
                );
            }
            return Some(fast);
        }
        let intrinsic = super::effective_ability_identity::intrinsic_ability_ids(
            self.pack.catalog(),
            &self.state.active_object(source)?.representation,
        )?;
        let current = self.current_characteristics_shared(source).ok()?;
        let mut abilities = self
            .activated_abilities_from_characteristics_in_zone(&current, zone, &intrinsic, source)?;
        abilities.extend(self.face_down_morph_activated_abilities(source, zone));
        Some(abilities)
    }

    pub(super) fn effective_activated_abilities_from_current(
        &self,
        source: vizier_core::ObjectId,
        current: &crate::state::CurrentCharacteristics,
    ) -> Option<Vec<(u32, &vizier_content_magic::AbilityDefinition)>> {
        if let Some(emblem) = self.emblem_source(source) {
            return self.emblem_activated_abilities(&emblem, source);
        }
        let state = self.state.active_object(source)?;
        let zone = match self.source_ability_zone(source)? {
            ZoneKind::Battlefield => vizier_content_magic::AbilityZone::Battlefield,
            ZoneKind::Graveyard => vizier_content_magic::AbilityZone::Graveyard,
            ZoneKind::Library => vizier_content_magic::AbilityZone::Library,
            ZoneKind::Hand => vizier_content_magic::AbilityZone::Hand,
            ZoneKind::Stack => vizier_content_magic::AbilityZone::Stack,
            ZoneKind::Exile => vizier_content_magic::AbilityZone::Exile,
            ZoneKind::Command => vizier_content_magic::AbilityZone::Command,
            ZoneKind::Ante => vizier_content_magic::AbilityZone::Ante,
        };
        let is_face_down = state
            .representation
            .card_like()
            .is_some_and(|card| card.face.face_down.is_some());
        if current.abilities.is_empty() && !is_face_down {
            return Some(Vec::new());
        }
        let intrinsic = super::effective_ability_identity::intrinsic_ability_ids(
            self.pack.catalog(),
            &state.representation,
        )?;
        let mut abilities = self
            .activated_abilities_from_characteristics_in_zone(current, zone, &intrinsic, source)?;
        if is_face_down {
            abilities.extend(self.face_down_morph_activated_abilities(source, zone));
        }
        Some(abilities)
    }

    /// A card, a token or an emblem (rule 114.4).
    pub(super) fn may_have_activation(&self, source: vizier_core::ObjectId) -> bool {
        self.is_card_like(source) || self.emblem_source(source).is_some()
    }

    /// The abilities and controller of an emblem, which has no other
    /// characteristic (rule 114.3), or `None` for another object.
    pub(super) fn emblem_source(
        &self,
        source: vizier_core::ObjectId,
    ) -> Option<crate::state::CurrentCharacteristics> {
        crate::state::emblem::retained_metadata(
            self.pack.catalog(),
            self.state.active_object(source)?,
        )
    }

    /// Its abilities function in the command zone (rule 114.4).
    fn emblem_activated_abilities(
        &self,
        emblem: &crate::state::CurrentCharacteristics,
        source: vizier_core::ObjectId,
    ) -> Option<Vec<(u32, &vizier_content_magic::AbilityDefinition)>> {
        self.activated_abilities_from_characteristics_in_zone(
            emblem,
            vizier_content_magic::AbilityZone::Command,
            &emblem.abilities,
            source,
        )
    }

    pub(super) fn activated_abilities_from_characteristics(
        &self,
        source: &crate::state::ObjectState,
        current: &crate::state::CurrentCharacteristics,
        intrinsic_ability_ids: &[vizier_content_magic::AbilityDefId],
    ) -> Option<Vec<(u32, &vizier_content_magic::AbilityDefinition)>> {
        self.activated_abilities_from_characteristics_in_zone(
            current,
            vizier_content_magic::AbilityZone::Battlefield,
            intrinsic_ability_ids,
            source.id,
        )
    }

    fn activated_abilities_from_characteristics_in_zone(
        &self,
        current: &crate::state::CurrentCharacteristics,
        zone: vizier_content_magic::AbilityZone,
        intrinsic_ability_ids: &[vizier_content_magic::AbilityDefId],
        source: vizier_core::ObjectId,
    ) -> Option<Vec<(u32, &vizier_content_magic::AbilityDefinition)>> {
        let expanded = grant_origin::expanded(self, source, &current.abilities)?;
        let definitions = super::effective_ability_identity::with_effective_ordinals(
            self.pack.catalog(),
            &expanded,
            intrinsic_ability_ids,
        )?;
        let mut effective = Vec::new();
        for (ordinal, ability) in definitions {
            if ability.kind == vizier_content_magic::AbilityKind::Activated
                && ability.active_zones.zones.contains(&zone)
                && ability.activation.as_ref().is_some_and(|activation| {
                    !activation.is_mana_ability
                        || mana_ability_needs_activation(self.pack.catalog(), ability)
                })
                && ability.programs.resolution.is_some()
            {
                effective.push((ordinal, ability));
            }
        }
        Some(effective)
    }

    pub(super) fn source_ability_zone(
        &self,
        source: vizier_core::ObjectId,
    ) -> Option<crate::state::ZoneKind> {
        let object = self.state.active_object(source)?;
        self.state
            .active_instance()
            .regions
            .get(object.location.region)
            .filter(|region| !crate::state::variant_deck::is_variant_deck(region))
            .map(|region| region.kind)
    }

    /// Locate an applicable activated ability granted by one exact permanent.
    ///
    /// `slot` is one-based among the activated abilities that this grantor
    /// alone gives the source, in the order of the source. Unknown slots,
    /// inactive grants and ambiguous origins return `None`. This query does
    /// not check priority, targets, or payment legality.
    ///
    /// A resolved spell or ability that grants an ability leaves no grantor
    /// object to name (rule 113.3b). A source that names itself counts every
    /// ability that it has beyond its own, in its order.
    #[must_use]
    pub fn effective_granted_activation_ordinal(
        &self,
        source: vizier_core::ObjectId,
        grantor: vizier_core::ObjectId,
        slot: u32,
    ) -> Option<u32> {
        let wanted = usize::try_from(slot.checked_sub(1)?).ok()?;
        let catalog = self.pack.catalog();
        // An emblem has abilities and no other characteristic (rule 114.3).
        let grantor_abilities = match crate::state::emblem::retained_metadata(
            catalog,
            self.state.objects().get(grantor)?,
        ) {
            Some(emblem) => emblem.abilities,
            None => self
                .current_characteristics_shared(grantor)
                .ok()?
                .abilities
                .clone(),
        };
        let source_object = self.state.active_object(source)?;
        let intrinsic = super::effective_ability_identity::intrinsic_ability_ids(
            catalog,
            &source_object.representation,
        )?;
        let mut found = Vec::new();
        // Slot references include mana abilities. The stack-only list
        // omits those that are paid immediately (rule 605.3b).
        let current = self.current_characteristics_shared(source).ok()?;
        let expanded = grant_origin::expanded(self, source, &current.abilities)?;
        let all = super::effective_ability_identity::with_effective_ordinals(
            catalog, &expanded, &intrinsic,
        )?;
        let announced = self.effective_activated_abilities(source)?;
        for (ordinal, granted) in all {
            if !announced
                .iter()
                .any(|(slot, ability)| *slot == ordinal && ability.id == granted.id)
                && self
                    .effective_mana_ability_definition(source, ordinal)
                    .is_none_or(|ability| ability.id != granted.id)
            {
                continue;
            }
            // A permanent can gain another instance of its own activated
            // ability. Only the original occurrence owns the printed ordinal.
            if intrinsic.contains(&granted.id) && (grantor != source || ordinal == granted.ordinal)
            {
                continue;
            }
            if grantor == source {
                found.push(ordinal);
                continue;
            }
            // A cost or an effect that names the granting object makes one
            // instance for each grant (rule 113.2c).
            if grant_origin::needs_origin(self, granted)
                || super::additional_cost::granted::names_grantor(&granted.additional_costs)
            {
                let instance = AbilityActivation {
                    source,
                    ability_ordinal: ordinal,
                };
                if grant_origin::origin(self, instance, granted)
                    != Some(ObjectReference::Live(grantor))
                {
                    continue;
                }
            } else if crate::state::characteristics::static_grant_sources(
                &self.state,
                catalog,
                &self.characteristic_rules,
                source,
                granted.id,
            )
            .ok()?
            .as_slice()
                != [grantor]
            {
                continue;
            }
            let mut matching = 0_usize;
            for id in &grantor_abilities {
                let ability = catalog.ability(*id)?;
                for contribution in &ability.static_contributions {
                    let program = catalog.program(contribution.program)?;
                    if let Ok(vizier_content_magic::StaticOperation::GrantAbility {
                        ordinal: linked,
                        independent: false,
                        only_if_no_rampage: false,
                    }) = vizier_content_magic::decode_static_operation(program)
                        && catalog.ability_on_owner(ability.owner, linked) == Some(granted.id)
                    {
                        matching += 1;
                    }
                }
            }
            if matching == 1 {
                found.push(ordinal);
            }
        }
        found.get(wanted).copied()
    }

    /// The activated ability `ordinal` of `source`: one announced with
    /// [`super::MagicCommand::ActivateAbility`], or else a mana ability that
    /// needs no announcement, whose own cost a payment may be paying.
    ///
    /// # Panics
    /// Memo verification asserts that the indexed and general ability lookups agree.
    pub fn effective_activated_ability_definition(
        &self,
        source: vizier_core::ObjectId,
        ordinal: u32,
    ) -> Option<&vizier_content_magic::AbilityDefinition> {
        if let Some((face, _)) = self.rules_query().plain_static_free_face(source)
            && let Some(zone) = self.source_ability_zone(source)
            && self
                .pack
                .face_spell_info(face.id)
                .is_some_and(|info| info.has_distinct_printed_ordinals)
        {
            let ability_zone = match zone {
                ZoneKind::Battlefield => vizier_content_magic::AbilityZone::Battlefield,
                ZoneKind::Graveyard => vizier_content_magic::AbilityZone::Graveyard,
                ZoneKind::Library => vizier_content_magic::AbilityZone::Library,
                ZoneKind::Hand => vizier_content_magic::AbilityZone::Hand,
                ZoneKind::Stack => vizier_content_magic::AbilityZone::Stack,
                ZoneKind::Exile => vizier_content_magic::AbilityZone::Exile,
                ZoneKind::Command => vizier_content_magic::AbilityZone::Command,
                ZoneKind::Ante => vizier_content_magic::AbilityZone::Ante,
            };
            if let Some(found) = face
                .abilities
                .iter()
                .filter_map(|id| self.pack.catalog().ability(*id))
                .find(|ability| {
                    ability.ordinal == ordinal
                        && ability.kind == vizier_content_magic::AbilityKind::Activated
                        && ability.active_zones.zones.contains(&ability_zone)
                        && ability.activation.is_some()
                        && ability.programs.resolution.is_some()
                })
            {
                if crate::state::verifying_memos() {
                    let slow = self
                        .effective_activated_abilities(source)
                        .and_then(|list| {
                            list.into_iter()
                                .find_map(|(eff, ab)| (eff == ordinal).then_some(ab))
                        })
                        .or_else(|| {
                            self.effective_mana_ability_definition(source, ordinal)
                                .filter(|ab| {
                                    !mana_ability_needs_activation(self.pack.catalog(), ab)
                                })
                        });
                    assert_eq!(
                        slow.map(|a| a.id),
                        Some(found.id),
                        "fast static-free effective_activated_ability_definition disagreed"
                    );
                }
                return Some(found);
            }
            if !self.pack.is_land(face.card) {
                return None;
            }
        }
        self.effective_activated_abilities(source)?
            .into_iter()
            .find_map(|(effective, ability)| (effective == ordinal).then_some(ability))
            .or_else(|| {
                self.effective_mana_ability_definition(source, ordinal)
                    .filter(|ability| !mana_ability_needs_activation(self.pack.catalog(), ability))
            })
    }

    pub(super) fn begin_activation(
        &mut self,
        meta: MagicCommandMeta,
        activation: AbilityActivation,
    ) -> MagicOutcome {
        if self.priority_holder() != Some(meta.player) {
            return rejected(CommandRejection::NoPriority);
        }
        if !self.may_have_activation(activation.source) {
            return rejected(CommandRejection::NotCard);
        }
        let Some(ability) = self
            .effective_activated_ability_definition(activation.source, activation.ability_ordinal)
            .cloned()
        else {
            return rejected(CommandRejection::UnknownAbility);
        };
        if super::web_slinging::ability(self, activation.source)
            .is_some_and(|cost| cost.id == ability.id)
        {
            return rejected(CommandRejection::UnknownAbility);
        }
        if super::surge::ability(self, activation.source)
            .is_some_and(|surge| surge.id == ability.id)
        {
            return rejected(CommandRejection::UnknownAbility);
        }
        if super::emerge::ability(self, activation.source)
            .is_some_and(|emerge| emerge.id == ability.id)
        {
            return rejected(CommandRejection::UnknownAbility);
        }
        if ability.activation.as_ref().is_none_or(|definition| {
            definition.is_mana_ability
                && !mana_ability_needs_activation(self.pack.catalog(), &ability)
        }) {
            return rejected(CommandRejection::UnknownAbility);
        }
        if !self.activation_source_can_pay(meta.player, activation, &ability) {
            return rejected(CommandRejection::CannotPay);
        }
        // A generic announcement can suspend before reaching mana selection.
        // Validate its choices before opening any such decision.
        if ability
            .activation
            .as_ref()
            .is_some_and(|cost| cost.is_mana_ability)
            && self
                .effective_mana_picks(
                    meta.player,
                    activation.source,
                    activation.ability_ordinal,
                    &ability,
                    false,
                )
                .is_err()
        {
            return rejected(CommandRejection::ManaSourceUnavailable);
        }
        let subject = super::in_flight::InFlightSubject::ActivatedAbility(activation);
        // The player elects between the keyword cost and an offer of {0} as
        // they activate (rules 601.2b and 602.2b).
        let offered = self.announcement_choices(meta.player, activation);
        if offered.offered.is_some() {
            if let Err(code) = self.activation_is_payable(meta.player, activation, &offered) {
                return rejected(code);
            }
            let modes = super::offered_cost::activation_election();
            return super::offered_cost::begin(self, meta, subject, modes);
        }
        let choices = StackChoices::default();
        if let Err(code) = self.activation_is_payable(meta.player, activation, &choices) {
            return rejected(code);
        }
        if ability.announcement_mode_choice().is_some() {
            return self.suspend_subject_for_modes(meta, subject);
        }
        if self.subject_has_variable_cost(subject) {
            return self.suspend_activation_for_variables(meta, activation);
        }
        let target_groups = self.legal_target_groups_for_subject(subject);
        // Targets that the game draws wait for the end of the activation.
        if super::random_targets::drawn(self, subject) {
            if !super::actions::target_groups_have_completion(&target_groups) {
                return rejected(CommandRejection::NoLegalTargets);
            }
        } else if !target_groups.is_empty() {
            return self.suspend_for_target(meta, subject, &target_groups);
        }
        if self.subject_cost_is_free(meta.player, subject, &choices)
            && self
                .phyrexian_life_payment_plan(meta.player, activation, &choices, &[], &[], &[])
                .is_none()
            && !self.subject_requires_cost_choice(subject)
        {
            self.finish_activation_with_sources(meta, activation, &choices, &[], None, false)
        } else if self.mana_color_is_missing(meta.player, activation, &choices) {
            rejected(CommandRejection::IllegalManaAbilityDecision)
        } else {
            self.suspend_subject_for_payment(meta, subject, &choices)
        }
    }

    /// The choices that are the easiest to pay as `player` announces this
    /// activation: with an offer of {0}, if one is open.
    pub(super) fn announcement_choices(
        &self,
        player: vizier_core::PlayerId,
        activation: AbilityActivation,
    ) -> StackChoices {
        let offered = super::keyword_offer::offer(self, player, activation);
        self.elected_choices(
            super::in_flight::InFlightSubject::ActivatedAbility(activation),
            offered.map(|offer| offer.ability),
        )
    }

    /// The choices of an activation after its player elected a way to pay.
    /// Under an offer of {0} a variable of the keyword cost is zero (rule
    /// 107.3b).
    fn elected_choices(
        &self,
        subject: super::in_flight::InFlightSubject,
        offered: Option<vizier_content_magic::AbilityDefId>,
    ) -> StackChoices {
        let mut choices = StackChoices {
            offered,
            ..StackChoices::default()
        };
        if offered.is_some() && self.subject_has_variable_cost(subject) {
            choices
                .variables
                .insert(crate::state::VariableId(0), crate::state::GameInt::ZERO);
        }
        choices
    }

    /// Go on with an activation whose player elected to pay its keyword cost,
    /// or `offered` rather than it.
    pub(super) fn announce_elected_activation(
        &mut self,
        meta: MagicCommandMeta,
        activation: AbilityActivation,
        offered: Option<vizier_content_magic::AbilityDefId>,
    ) -> MagicOutcome {
        let subject = super::in_flight::InFlightSubject::ActivatedAbility(activation);
        let choices = self.elected_choices(subject, offered);
        if let Err(code) = self.activation_is_payable(meta.player, activation, &choices) {
            return rejected(code);
        }
        if offered.is_none() && self.subject_has_variable_cost(subject) {
            return self.suspend_activation_for_variables(meta, activation);
        }
        self.continue_with_choices(meta, subject, choices)
    }

    /// Whether `player` can complete the activation with `choices`.
    fn activation_is_payable(
        &self,
        player: vizier_core::PlayerId,
        activation: AbilityActivation,
        choices: &StackChoices,
    ) -> Result<(), CommandRejection> {
        let subject = super::in_flight::InFlightSubject::ActivatedAbility(activation);
        let variable = choices.offered.is_none() && self.subject_has_variable_cost(subject);
        if !variable && !self.additional_costs_have_completion(player, subject, choices) {
            return Err(CommandRejection::CannotPay);
        }
        let modal = self
            .effective_activated_ability_definition(activation.source, activation.ability_ordinal)
            .is_some_and(|ability| ability.announcement_mode_choice().is_some());
        if modal && !self.modal_ability_has_completion(subject) {
            return Err(CommandRejection::NoLegalTargets);
        }
        if variable {
            return Ok(());
        }
        let target_groups = if modal {
            Vec::new()
        } else {
            self.legal_target_groups_for_subject(subject)
        };
        // A generic hybrid cost has a requirement list for each way to pay it.
        let Some(options) = self.requirements_options_with_static_modifiers(subject, choices)
        else {
            return Err(CommandRejection::CannotPay);
        };
        let state = self.player(player).expect("validated player");
        let permissions = self.mana_spend_permissions_for_subject(player, subject);
        let pool_can_pay = options.iter().any(|(requirements, _)| {
            spend_mana(
                &state.mana,
                requirements,
                &self.mana_spend_kind_for_subject(subject),
                &permissions,
                self.unlimited_mana_for(player),
            )
            .is_some()
        });
        let life_payment =
            self.phyrexian_life_payment_plan(player, activation, choices, &[], &[], &[]);
        if !modal
            && !pool_can_pay
            && options.iter().all(|(requirements, _)| {
                self.auto_pay_plan_for_subject_with_selected(player, subject, requirements, &[])
                    .is_none()
            })
            && life_payment.is_none()
            && !self.has_legal_targeted_cost_reduction(subject, &target_groups)
        {
            return Err(CommandRejection::CannotPay);
        }
        if !modal && !super::actions::target_groups_have_completion(&target_groups) {
            return Err(CommandRejection::NoLegalTargets);
        }
        Ok(())
    }

    pub(super) fn finish_activation_with_sources(
        &mut self,
        meta: MagicCommandMeta,
        activation: AbilityActivation,
        choices: &StackChoices,
        sources: &[ManaAbilityActivation],
        selected_mana_kind: Option<crate::state::ManaPick>,
        pay_phyrexian_life: impl Into<super::phyrexian_payment::LifePayment>,
    ) -> MagicOutcome {
        let pay_phyrexian_life = pay_phyrexian_life.into();
        let suspended = self.in_flight.take();
        if let Some(value) = &suspended
            && (!super::command::same_transaction(value.meta, meta)
                || value.subject != super::in_flight::InFlightSubject::ActivatedAbility(activation))
        {
            self.in_flight = suspended;
            return rejected(CommandRejection::InvalidInFlightCast);
        }
        let begun = suspended.is_some();
        let ability = match self.activation_definition_for_payment(meta.player, activation, begun) {
            Ok(ability) => ability,
            Err(reason) => {
                self.in_flight = suspended;
                return rejected(reason);
            }
        };
        let subject = super::in_flight::InFlightSubject::ActivatedAbility(activation);
        let before_mana = self
            .player(meta.player)
            .expect("validated player")
            .mana
            .clone();
        // Floating mana is spent only as a payment chose it; an activation
        // that asked for none spends none.
        let Some(floating) = self.chosen_floating(suspended.as_ref(), meta.player) else {
            self.in_flight = suspended;
            return rejected(CommandRejection::CannotPay);
        };
        let mut payable_mana = floating.chosen;
        // The cap of waterbend helpers reads X from the cursor.
        if super::payment::waterbend::reads_cursor(&ability) {
            self.in_flight.clone_from(&suspended);
        }
        let special_sources = suspended
            .as_ref()
            .map_or(&[][..], |value| value.activated_special_mana.as_slice());
        let mut source_plan = match self.source_activation_plan_for_subject(
            meta.player,
            subject,
            sources,
            special_sources,
            suspended.as_ref().map(|cursor| &cursor.source_mana_rewards),
            &mut payable_mana,
        ) {
            Ok(value) => value,
            Err(error) => {
                self.in_flight = suspended;
                return rejected(error);
            }
        };
        let Some((requirements, static_cost_modifiers, life_amount, mut payment)) = self
            .select_activation_payment(
                meta.player,
                activation,
                choices,
                &payable_mana,
                pay_phyrexian_life,
            )
        else {
            self.in_flight = suspended;
            return rejected(CommandRejection::CannotPay);
        };
        self.in_flight = None;
        super::payment::waterbend::finalize(&mut payment);
        if activation_costs_conflict(&ability, activation.source, choices, &source_plan) {
            self.in_flight = suspended;
            return rejected(CommandRejection::CannotPay);
        }
        let Some(mut additional_plan) = self.additional_cost_plan(
            meta.player,
            subject,
            choices,
            source_plan.preceding_zone_changes_and_captures(),
            &source_plan.mutations,
        ) else {
            self.in_flight = suspended;
            return rejected(CommandRejection::CannotPay);
        };
        if super::additional_cost::hand::append(self, meta.player, subject, &mut source_plan)
            .is_err()
        {
            self.in_flight = suspended;
            return rejected(CommandRejection::CannotPay);
        }
        source_plan.mutations.extend(additional_plan.mutations);
        if !append_phyrexian_life_payment(
            self,
            meta.player,
            life_amount,
            &mut source_plan.mutations,
        ) {
            self.in_flight = suspended;
            return rejected(CommandRejection::CannotPay);
        }
        // The exiles of this cost go on the record of the source. The mana
        // sources that paid before it are not abilities of the source.
        let record = super::exile_record::source_holder(
            &self.pack,
            ability.id,
            &ObjectReference::Live(activation.source),
        );
        if let Some(host) = record {
            let costs = additional_plan.zone_change_batches.iter_mut().flatten();
            super::exile_record::mark(&self.state, costs, host);
        }
        source_plan
            .zone_change_batches
            .extend(additional_plan.zone_change_batches);
        let before_library_cost = source_plan.zone_change_batches.len();
        if super::additional_cost::library_top::append(self, meta.player, subject, &mut source_plan)
            .is_err()
        {
            self.in_flight = suspended;
            return rejected(CommandRejection::CannotPay);
        }
        if let Some(host) = record {
            let costs = source_plan.zone_change_batches[before_library_cost..]
                .iter_mut()
                .flatten();
            super::exile_record::mark(&self.state, costs, host);
        }
        let locked_choices = additional_plan.locked_choices;
        if let Err(error) = self.pay_variable_source_counter_cost(
            activation,
            &ability,
            choices,
            &mut source_plan.mutations,
        ) {
            self.in_flight = suspended;
            return match error {
                ActivationSourceCostError::CannotPay => rejected(CommandRejection::CannotPay),
                ActivationSourceCostError::Fault(error) => faulted(error),
            };
        }
        self.append_activation_tracking_unless_face_up(
            meta.player,
            activation,
            &ability,
            &mut source_plan.mutations,
        );
        let (activation_cost, ability_source) = match self.prepare_activation_source_costs(
            meta.player,
            activation,
            &ability,
            requirements,
            choices,
            &mut source_plan,
        ) {
            Ok(cost) => cost,
            Err(ActivationSourceCostError::CannotPay) => {
                self.in_flight = suspended;
                return rejected(CommandRejection::CannotPay);
            }
            Err(ActivationSourceCostError::Fault(error)) => {
                self.in_flight = suspended;
                return faulted(error);
            }
        };
        if ability
            .activation
            .as_ref()
            .is_some_and(|definition| definition.is_mana_ability)
        {
            return self.finish_mana_activation(ManaActivationCommit {
                meta,
                activation,
                choices,
                selected_mana_kind,
                ability_source,
                before_mana,
                after_mana: floating.kept.into_iter().chain(payment.remaining).collect(),
                source_plan,
                random_discards: additional_plan.random_discards,
                suspended,
            });
        }
        let (object, program) = match super::activation_stack::prepare(
            self,
            &ability,
            choices,
            &source_plan.zone_change_batches,
        ) {
            Ok(value) => value,
            Err(error) => {
                self.in_flight = suspended;
                return faulted(error);
            }
        };
        let activation_cost =
            Self::activation_cost_with_static_modifiers(activation_cost, static_cost_modifiers);
        let Some(mut captured) =
            self.activation_captures(&ability, &ability_source, choices, &locked_choices)
        else {
            self.in_flight = suspended;
            return faulted(EngineFault::AbilityDefinition);
        };
        if self
            .capture_origins(activation, &ability, &mut captured)
            .is_none()
        {
            self.in_flight = suspended;
            return faulted(EngineFault::AbilityDefinition);
        }
        if let Err(error) = read_as_paid(
            &mut captured,
            self.state.last_known.len(),
            &source_plan.zone_change_batches,
        ) {
            self.in_flight = suspended;
            return match error {
                ActivationSourceCostError::CannotPay => rejected(CommandRejection::CannotPay),
                ActivationSourceCostError::Fault(error) => faulted(error),
            };
        }
        self.finish_regular_activation(RegularActivationCommit {
            meta,
            activation,
            source: activation.source,
            ability_source,
            object,
            definition: ability.id,
            program,
            choices: locked_choices,
            captured,
            cost: activation_cost,
            payment: payment.record,
            before_mana,
            after_mana: floating.kept.into_iter().chain(payment.remaining).collect(),
            source_plan,
            random_discards: additional_plan.random_discards,
            suspended,
        })
    }

    /// The permanent that grants the ability and the one that it exiles for,
    /// when the ability names them. `None` is an origin that is not known.
    fn capture_origins(
        &self,
        activation: AbilityActivation,
        ability: &vizier_content_magic::AbilityDefinition,
        captured: &mut Vec<TypedValue>,
    ) -> Option<()> {
        if grant_origin::needs_origin(self, ability) {
            let origin = grant_origin::origin(self, activation, ability)?;
            captured.push(TypedValue::Object(origin));
        }
        if super::imprint::is_exiler(ability) {
            let origin = super::imprint::activation_origin(self, activation, ability)?;
            captured.push(TypedValue::Object(origin));
        }
        Some(())
    }

    fn activation_definition_for_payment(
        &self,
        player: vizier_core::PlayerId,
        activation: AbilityActivation,
        begun: bool,
    ) -> Result<vizier_content_magic::AbilityDefinition, CommandRejection> {
        if !self.may_have_activation(activation.source) {
            return Err(CommandRejection::NotCard);
        }
        let ability = self
            .effective_activated_ability_definition(activation.source, activation.ability_ordinal)
            .ok_or(CommandRejection::UnknownAbility)?;
        let can_pay = if begun {
            self.begun_activation_can_pay(player, activation, ability)
        } else {
            self.activation_source_can_pay(player, activation, ability)
        };
        if !can_pay {
            return Err(CommandRejection::CannotPay);
        }
        Ok(ability.clone())
    }

    fn finish_regular_activation(&mut self, mut commit: RegularActivationCommit) -> MagicOutcome {
        if let Err(error) = self.retain_paid_mana_sources(&mut commit.payment, &commit.source_plan)
        {
            self.in_flight = commit.suspended;
            return faulted(error);
        }
        if super::room::unlock_selection(self.pack.catalog(), commit.definition).is_some() {
            return self.finish_room_unlock_as_special_action(commit);
        }
        let catalog = self.pack.catalog();
        let printed_morph = catalog.ability(commit.definition).is_some_and(|ability| {
            super::morph::is_printed_morph(&self.pack, ability)
                && super::face_down_cast::is_face_down(self, commit.source)
        });
        if printed_morph
            || catalog.program(commit.program).is_some_and(|program| {
                super::program_action::turns_source_face_up(&program.operations)
            })
        {
            return self.finish_face_up_as_special_action(commit);
        }
        if let Some(outcome) = super::random_targets::of_activation(
            self,
            commit.activation,
            &mut commit.choices,
            &mut commit.source_plan.mutations,
        ) {
            self.in_flight = commit.suspended;
            return outcome;
        }
        let forecasts = forecast_source::retain(&mut commit);
        let chosen_modes = commit.choices.modes.clone();
        let RegularActivationCommit {
            activation: _,
            meta,
            source,
            ability_source,
            object,
            definition,
            program,
            choices,
            captured,
            cost,
            payment,
            before_mana,
            after_mana,
            mut source_plan,
            random_discards,
            suspended,
        } = commit;
        super::mana_damage::retain_cursor(self, &source_plan.mana_activations, suspended.as_ref());
        source_plan.mutations.push(MagicEventKind::ManaChanged {
            game: self.state.active_game_id(),
            player: meta.player,
            before: before_mana,
            after: after_mana,
        });
        let payment_prefix = source_plan.take_payment_prefix();
        let mut after = vec![
            self.activated_ability_created_event(ActivatedAbilityObject {
                object,
                player: meta.player,
                definition,
                source: ability_source,
                program,
                choices,
                captured,
                cost,
                payment,
            }),
            self.reset_priority_mutation(meta.player),
        ];
        if self
            .pack
            .catalog()
            .ability(definition)
            .is_some_and(super::ninjutsu::is_ability)
            || !forecasts && self.activates_from_hidden_zone(source, &source_plan)
        {
            match super::ninjutsu::reveal(self.rules_query(), source, object) {
                Ok(events) => after.extend(events),
                Err(error) => {
                    self.in_flight = suspended;
                    return faulted(error);
                }
            }
        }
        if forecasts {
            match super::forecast::reveal(self.rules_query(), source) {
                Ok(events) => after.extend(events),
                Err(error) => {
                    self.in_flight = suspended;
                    return faulted(error);
                }
            }
        }
        evidence::append_event(self, definition, meta.player, &mut after);
        // A source that a cost moves is a new object with no record.
        if !source_plan
            .zone_change_batches
            .iter()
            .flatten()
            .any(|change| change.object == source)
            && let Some(ability) = self.pack.catalog().ability(definition)
        {
            after.extend(super::modes_chosen::record(
                self.rules_query(),
                ability,
                &ObjectReference::Live(source),
                &chosen_modes,
                &source_plan.mutations,
            ));
        }
        let outcome = self.commit_plan(
            meta,
            RulesSource::Object(ObjectReference::Live(source)),
            BoundaryPlan {
                lifelink: None,
                reveal_grants: Vec::new(),
                payment_prefix,
                before: source_plan.mutations,
                before_zone_change_batches: Vec::new(),
                middle: Vec::new(),
                middle_zone_change_batches: Vec::new(),
                post_middle: Vec::new(),
                conditional_zone_moves: Vec::new(),
                library_edits: Vec::new(),
                draws: Vec::new(),
                ordered_draws: Vec::new(),
                random_discards,
                zone_change_batches: source_plan.zone_change_batches,
                post_zone_change_library_edits: Vec::new(),
                after,
                mana_activations: source_plan.mana_activations,
            },
        );
        self.restore_activation_suspension(outcome.refused(), suspended);
        outcome
    }

    /// Whether the cost leaves the source card in a hand. Such a card stays
    /// revealed while its ability is on the stack (rule 602.2a).
    fn activates_from_hidden_zone(
        &self,
        source: vizier_core::ObjectId,
        plan: &super::payment::ManaSourcePaymentPlan,
    ) -> bool {
        self.source_ability_zone(source) == Some(ZoneKind::Hand)
            && !plan
                .zone_change_batches
                .iter()
                .flatten()
                .any(|change| change.object == source)
    }

    fn append_activation_tracking_unless_face_up(
        &self,
        player: vizier_core::PlayerId,
        selected: AbilityActivation,
        ability: &vizier_content_magic::AbilityDefinition,
        mutations: &mut Vec<MagicEventKind>,
    ) {
        let face_up = ability
            .programs
            .resolution
            .and_then(|id| self.pack.catalog().program(id))
            .is_some_and(|program| {
                super::program_action::turns_source_face_up(&program.operations)
            });
        if !face_up {
            self.append_activation_tracking(player, selected, ability, mutations);
        }
    }

    #[cold]
    #[inline(never)]
    fn finish_face_up_as_special_action(
        &mut self,
        commit: RegularActivationCommit,
    ) -> MagicOutcome {
        let RegularActivationCommit {
            meta,
            source,
            before_mana,
            after_mana,
            mut source_plan,
            random_discards,
            suspended,
            program,
            choices,
            ..
        } = commit;
        let paid_x = choices
            .variables
            .get(&crate::state::VariableId(0))
            .map_or(0, |value| value.get());
        let Some(reveal) = super::face_down_cast::turn_face_up_mutation(self, source) else {
            self.in_flight = suspended;
            return rejected(CommandRejection::UnknownAbility);
        };
        super::mana_damage::retain_cursor(self, &source_plan.mana_activations, suspended.as_ref());
        source_plan.mutations.push(MagicEventKind::ManaChanged {
            game: self.state.active_game_id(),
            player: meta.player,
            before: before_mana,
            after: after_mana,
        });
        let mut turned = vec![reveal];
        if self.pack.catalog().program(program).is_some_and(|program| {
            super::program_action::contains(
                &program.operations,
                vizier_rules::ActionKind::TurnSourceFaceUpWithPlusOneCounter,
            )
        }) && let Err(error) = super::core_action_face_up::add_counter(self, source, &mut turned)
        {
            self.in_flight = suspended;
            return faulted(error);
        }
        if let Err(error) = super::core_action_face_up::as_turned_face_up(
            self,
            meta.player,
            source,
            paid_x,
            &mut turned,
        ) {
            self.in_flight = suspended;
            return faulted(error);
        }
        // A cost that moves cards is paid before the permanent turns face up,
        // so its new abilities do not see those moves (rule 702.37e).
        if source_plan.zone_change_batches.iter().all(Vec::is_empty) {
            source_plan.mutations.append(&mut turned);
        }
        // The player receives priority again, and the passes from before
        // do not count (rules 116.3 and 117.3c).
        turned.push(self.reset_priority_mutation(meta.player));
        let outcome = self.commit_plan(
            meta,
            RulesSource::Object(ObjectReference::Live(source)),
            BoundaryPlan {
                lifelink: None,
                reveal_grants: Vec::new(),
                payment_prefix: Vec::new(),
                before: source_plan.mutations,
                before_zone_change_batches: Vec::new(),
                middle: Vec::new(),
                middle_zone_change_batches: Vec::new(),
                post_middle: Vec::new(),
                conditional_zone_moves: Vec::new(),
                library_edits: Vec::new(),
                draws: Vec::new(),
                ordered_draws: Vec::new(),
                random_discards,
                zone_change_batches: source_plan.zone_change_batches,
                post_zone_change_library_edits: Vec::new(),
                after: turned,
                mana_activations: source_plan.mana_activations,
            },
        );
        self.restore_activation_suspension(outcome.refused(), suspended);
        outcome
    }

    fn restore_activation_suspension(
        &mut self,
        refused: bool,
        suspended: Option<super::in_flight::InFlightAction>,
    ) {
        if refused {
            self.in_flight = suspended;
        }
    }

    fn finish_paid_mana_activation(
        &mut self,
        meta: MagicCommandMeta,
        paid: PaidManaActivation,
    ) -> MagicOutcome {
        let PaidManaActivation {
            activation,
            selected,
            ability_source,
            evaluation_choices,
            mut before_mana,
            mut after_mana,
            mut source_plan,
            random_discards,
            suspended,
        } = paid;
        // The payment announced the number that the mana program reads. A
        // program without a named color reads it from the choices.
        let announced = self.with_announced_counters(selected, &evaluation_choices);
        let produced_mana = if selected.mana_kind.is_some() {
            self.checked_mana_units_with_triggered_mana_choices(meta.player, announced, None)
        } else {
            self.checked_mana_units_with_choices_for(meta.player, selected, &evaluation_choices)
        };
        let mut produced_mana = match produced_mana {
            Ok(units) => units,
            Err(error) => {
                self.in_flight = suspended;
                return faulted(error);
            }
        };
        if let ObjectReference::LastKnown(last_known) = ability_source {
            for unit in &mut produced_mana {
                if unit.source == ObjectReference::Live(activation.source) {
                    unit.source = ObjectReference::LastKnown(last_known);
                }
            }
        }
        // Cost moves rebind floating mana in the state before this event is
        // applied. Its precondition and retained units must name those same
        // source incarnations, including mana from earlier activations.
        if let Err(error) = cost_mana_sources::rebind(
            before_mana.iter_mut().chain(after_mana.iter_mut()),
            self.state.last_known.len(),
            &source_plan.zone_change_batches,
        ) {
            self.in_flight = suspended;
            return faulted(error);
        }
        let evaluation_choices = selected.mana_kind.is_none().then_some(&evaluation_choices);
        if let Err(error) = self
            .append_mana_followups(
                meta.player,
                announced,
                evaluation_choices,
                &mut source_plan.mutations,
            )
            .and_then(|()| {
                self.apply_mana_ability_counter_changes(
                    meta.player,
                    announced,
                    evaluation_choices,
                    &mut source_plan.mutations,
                )
            })
        {
            self.in_flight = suspended;
            return faulted(error);
        }
        after_mana.extend(produced_mana);
        let mut after = vec![
            MagicEventKind::ManaChanged {
                game: self.state.active_game_id(),
                player: meta.player,
                before: before_mana,
                after: after_mana,
            },
            self.reset_priority_mutation(meta.player),
        ];
        evidence::append_mana_event(self, selected, meta.player, &mut after);
        source_plan
            .mana_activations
            .push(super::command::ManaActivationObservation {
                address: self.state.active_flow_address(),
                player: meta.player,
                activation: selected,
            });
        super::mana_damage::retain_cursor(self, &source_plan.mana_activations, suspended.as_ref());
        let outcome = self.commit_plan(
            meta,
            RulesSource::Object(ObjectReference::Live(activation.source)),
            BoundaryPlan {
                lifelink: None,
                reveal_grants: Vec::new(),
                payment_prefix: Vec::new(),
                before: source_plan.mutations,
                before_zone_change_batches: Vec::new(),
                middle: Vec::new(),
                middle_zone_change_batches: Vec::new(),
                post_middle: Vec::new(),
                conditional_zone_moves: Vec::new(),
                library_edits: Vec::new(),
                draws: Vec::new(),
                ordered_draws: Vec::new(),
                random_discards,
                zone_change_batches: source_plan.zone_change_batches,
                post_zone_change_library_edits: Vec::new(),
                after,
                mana_activations: source_plan.mana_activations,
            },
        );
        if outcome.refused() {
            self.in_flight = suspended;
        }
        outcome
    }

    fn finish_mana_activation(&mut self, commit: ManaActivationCommit<'_>) -> MagicOutcome {
        let ManaActivationCommit {
            meta,
            activation,
            choices,
            selected_mana_kind,
            ability_source,
            before_mana,
            after_mana,
            source_plan,
            random_discards,
            suspended,
        } = commit;
        let selected = ManaAbilityActivation {
            source: activation.source,
            ability_ordinal: activation.ability_ordinal,
            mana_kind: selected_mana_kind,
            sacrifice: None,
            counters_removed: None,
        };
        let mana_kind_choices = match self.effective_mana_ability_kind_choices_for(
            meta.player,
            activation.source,
            activation.ability_ordinal,
        ) {
            Ok(choices) => choices,
            Err(error) => {
                self.in_flight = suspended;
                return faulted(error);
            }
        };
        if selected_mana_kind.is_some_and(|kind| {
            !self.mana_pick_offered(
                meta.player,
                activation.source,
                activation.ability_ordinal,
                &mana_kind_choices,
                kind,
            )
        }) || (mana_kind_choices.is_empty() && selected_mana_kind.is_some())
        {
            self.in_flight = suspended;
            return faulted(EngineFault::ManaAbilityShape);
        }
        // X is zero: no mana is added, so no color is asked.
        let selected_mana_kind = selected_mana_kind.or_else(|| {
            mana_kind_choices
                .first()
                .copied()
                .filter(|_| removes_no_counter(choices))
        });
        let selected = ManaAbilityActivation {
            mana_kind: selected_mana_kind,
            ..selected
        };
        if !mana_kind_choices.is_empty() && selected_mana_kind.is_none() {
            if let Some(suspended) = suspended {
                self.in_flight = Some(suspended);
                return rejected(CommandRejection::IllegalManaAbilityDecision);
            }
            return self.suspend_subject_for_payment(
                meta,
                super::in_flight::InFlightSubject::ActivatedAbility(activation),
                choices,
            );
        }
        self.finish_paid_mana_activation(
            meta,
            PaidManaActivation {
                activation,
                selected,
                ability_source,
                // Evaluate object-derived mana before the cost boundary moves objects.
                evaluation_choices: choices.clone(),
                before_mana,
                after_mana,
                source_plan,
                random_discards,
                suspended,
            },
        )
    }

    fn activation_cost_with_static_modifiers(
        mut activation_cost: LockedCost,
        modifiers: super::cost_increase::AppliedStaticCostModifiers,
    ) -> LockedCost {
        modifiers.record_in(&mut activation_cost);
        activation_cost
    }

    fn activated_ability_created_event(&self, stack: ActivatedAbilityObject) -> MagicEventKind {
        let source_control_epoch = super::effect_creation::source_control::announcement_epoch(
            self.rules_query(),
            stack.program,
            &stack.source,
            stack.player,
        );
        MagicEventKind::ObjectCreated {
            object: Box::new(super::stack_object::ability(
                &self.state,
                stack.object,
                StackAbilityState {
                    is_copy: false,
                    instance: ability_instance(stack.object),
                    owner: stack.player,
                    controller: stack.player,
                    kind: StackAbilityKind::Activated,
                    definition: stack.definition,
                    source: stack.source,
                    captured: stack.captured,
                    program: stack.program,
                    choices: stack.choices,
                    activation_cost: Some(stack.cost),
                    source_tap_epoch: super::program_action::records_source_tap(
                        self.pack.catalog(),
                        stack.definition,
                        stack.program,
                    )
                    .then_some(self.state.next_timestamp),
                    source_control_epoch,
                    payment: stack.payment,
                    created_by: self.state.next_event,
                },
            )),
            placement: RegionPlacement::Top,
        }
    }

    // Preserve choices whose earlier mana activation actually leaves the
    // announced source tapped. Stun can replace another untap of that source.
    pub(super) fn mana_source_keeps_untap_cost(
        &self,
        activation: ManaAbilityActivation,
        source: vizier_core::ObjectId,
    ) -> bool {
        if self.mana_activation_disposes_object(activation, source) {
            return false;
        }
        if activation.source != source {
            return true;
        }
        let uses_untap_symbol = self
            .effective_mana_ability_definition(activation.source, activation.ability_ordinal)
            .and_then(|ability| ability.activation.as_ref())
            .is_some_and(|cost| cost.untaps_source);
        !uses_untap_symbol
            || super::counter_replacement::has(
                self.rules_query(),
                source,
                vizier_content_magic::CounterKind::Stun,
            )
    }

    pub(super) fn plan_activation_source_symbol(
        &self,
        source: vizier_core::ObjectId,
        cost: &vizier_content_magic::ActivationDefinition,
        actor: Option<vizier_core::PlayerId>,
        source_plan: &mut super::payment::ManaSourcePaymentPlan,
    ) -> Result<(), ActivationSourceCostError> {
        let Some(tapped) = cost.source_symbol_tap_state() else {
            return Ok(());
        };
        // Tap sources are reserved by the outer payment or used only once
        // by its source executor. An untap can follow an earlier stun payment
        // on the same source, so it needs the staged state.
        let mut mutation = super::trigger_tapped::mutation(
            self.rules_query(),
            (!tapped).then_some(&*source_plan),
            &TargetRef::Object(source),
            tapped,
        )
        .map_err(ActivationSourceCostError::Fault)?
        .ok_or(ActivationSourceCostError::CannotPay)?;
        if tapped && let MagicEventKind::PermanentChanged { tapped_by, .. } = &mut mutation {
            *tapped_by = actor;
        }
        source_plan.mutations.push(mutation);
        Ok(())
    }

    fn lock_activation_source_costs(
        &self,
        player: vizier_core::PlayerId,
        activation: AbilityActivation,
        ability: &vizier_content_magic::AbilityDefinition,
        requirements: Vec<crate::state::ManaRequirement>,
        source_plan: &mut super::payment::ManaSourcePaymentPlan,
    ) -> Result<LockedCost, ActivationSourceCostError> {
        let cost = ability
            .activation
            .as_ref()
            .ok_or(ActivationSourceCostError::Fault(
                EngineFault::AbilityDefinition,
            ))?;
        self.plan_activation_source_symbol(activation.source, cost, Some(player), source_plan)?;
        if let Some(counter) = cost.source_counter_cost {
            super::source_counter::pay_cost(
                self,
                activation.source,
                counter,
                &mut source_plan.mutations,
            )
            .map_err(ActivationSourceCostError::Fault)?;
        }
        Ok(LockedCost::activation(
            requirements,
            cost,
            cost.source_counter_cost.is_some()
                || cost.loyalty_cost.is_some()
                || ability.activation_time_source_counter_payment().is_some(),
            ability.additional_costs.len(),
        ))
    }

    fn prepare_activation_source_costs(
        &self,
        player: vizier_core::PlayerId,
        activation: AbilityActivation,
        ability: &vizier_content_magic::AbilityDefinition,
        requirements: Vec<ManaRequirement>,
        choices: &StackChoices,
        source_plan: &mut super::payment::ManaSourcePaymentPlan,
    ) -> Result<(LockedCost, ObjectReference), ActivationSourceCostError> {
        let source_disposition = ability
            .activation
            .as_ref()
            .ok_or(ActivationSourceCostError::Fault(
                EngineFault::AbilityDefinition,
            ))?
            .source_disposition;
        let cost = self.lock_activation_source_costs(
            player,
            activation,
            ability,
            requirements,
            source_plan,
        )?;
        if let Some(reference) = source_cost_reference(
            activation.source,
            self.state.last_known.len(),
            &source_plan.zone_change_batches,
        )? {
            // A chosen additional sacrifice can move the ability's own source.
            // The stack object must retain the pre-move incarnation.
            if ability_disposes_source(ability) {
                return Err(ActivationSourceCostError::CannotPay);
            }
            return Ok((cost, reference));
        }
        if !ability_disposes_source(ability) {
            return Ok((cost, ObjectReference::Live(activation.source)));
        }
        let last_known_index = self
            .state
            .last_known
            .len()
            .checked_add(source_plan.zone_change_batches.iter().map(Vec::len).sum())
            .and_then(|index| u32::try_from(index).ok())
            .ok_or(ActivationSourceCostError::Fault(EngineFault::ZoneChange))?;
        let mut request = self
            .activation_source_disposition_request(activation.source, source_disposition)
            .map_err(ActivationSourceCostError::Fault)?
            .ok_or(ActivationSourceCostError::CannotPay)?;
        super::kicker_record::cycled_x(&mut request, choices, self.state.next_timestamp)
            .map_err(ActivationSourceCostError::Fault)?;
        source_plan.zone_change_batches.push(vec![request]);
        Ok((
            cost,
            ObjectReference::LastKnown(LastKnownId::from_index(last_known_index)),
        ))
    }

    fn pay_variable_source_counter_cost(
        &self,
        activation: AbilityActivation,
        ability: &vizier_content_magic::AbilityDefinition,
        choices: &StackChoices,
        mutations: &mut Vec<MagicEventKind>,
    ) -> Result<(), ActivationSourceCostError> {
        super::loyalty_activation::pay(self, activation, ability, choices, mutations)
            .map_err(|_| ActivationSourceCostError::CannotPay)?;
        let Some((counter, variable)) = ability.activation_time_source_counter_payment() else {
            return Ok(());
        };
        let amount = choices
            .variables
            .get(&crate::state::VariableId(u32::from(variable)))
            .map(|value| value.get())
            .ok_or(ActivationSourceCostError::CannotPay)?;
        super::source_counter::pay_amount(self, activation.source, counter, amount, mutations)
            .map_err(|_| ActivationSourceCostError::CannotPay)
    }

    pub(super) fn activation_source_disposition_request(
        &self,
        source: vizier_core::ObjectId,
        disposition: vizier_content_magic::ActivationSourceDisposition,
    ) -> Result<Option<ZoneChangeRequest>, EngineFault> {
        let request = match disposition {
            vizier_content_magic::ActivationSourceDisposition::None => return Ok(None),
            vizier_content_magic::ActivationSourceDisposition::Sacrifice => {
                // A cost that sacrifices such a source can't be paid.
                if !super::forbidden_change::can_be_sacrificed(self.rules_query(), source) {
                    return Ok(None);
                }
                let owner = self.owner(source).ok_or(EngineFault::AbilityDefinition)?;
                ZoneChangeRequest::move_to(
                    source,
                    self.state.active_game_id(),
                    self.location(ZoneKind::Graveyard, Some(owner)),
                    RegionPlacement::Top,
                    ObjectRole::ZoneCard,
                )
                .with_reason(crate::state::ZoneMoveReason::Sacrifice)
            }
            vizier_content_magic::ActivationSourceDisposition::Exile => ZoneChangeRequest::move_to(
                source,
                self.state.active_game_id(),
                self.location(ZoneKind::Exile, None),
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            ),
            vizier_content_magic::ActivationSourceDisposition::Discard
            | vizier_content_magic::ActivationSourceDisposition::Cycle => {
                let cause =
                    if disposition == vizier_content_magic::ActivationSourceDisposition::Cycle {
                        DiscardCause::Cycling
                    } else {
                        DiscardCause::Cost
                    };
                let owner = self.owner(source).ok_or(EngineFault::AbilityDefinition)?;
                ZoneChangeRequest::move_to(
                    source,
                    self.state.active_game_id(),
                    self.location(ZoneKind::Graveyard, Some(owner)),
                    RegionPlacement::Top,
                    ObjectRole::ZoneCard,
                )
                .with_reason(ZoneMoveReason::Discard(cause))
            }
        };
        Ok(Some(request))
    }

    /// Whether the engine pays this special action as an activation: turn a
    /// permanent face up, unlock a door or plot a card (rules 116.2b,
    /// 709.5e and 702.170a). It activates no ability.
    pub(super) fn pays_special_action(&self, selected: AbilityActivation) -> bool {
        super::morph::turn_up_keyword(self, selected).is_some()
            || super::cost_activation_filter::special_action(self, selected).is_some()
    }

    pub(super) fn activated_abilities_prohibited(
        &self,
        source: vizier_core::ObjectId,
        player: vizier_core::PlayerId,
    ) -> bool {
        super::detain::is_detained(self, source)
            || self
                .static_restrictions_for_player(source, Some(player))
                .is_none_or(|restrictions| {
                    restrictions
                        .contains(&vizier_content_magic::StaticRestriction::CantActivateAbilities)
                })
    }

    pub(super) fn activation_source_can_pay(
        &self,
        player: vizier_core::PlayerId,
        activation: AbilityActivation,
        ability: &vizier_content_magic::AbilityDefinition,
    ) -> bool {
        self.activation_source_can_pay_at(player, activation, ability, ConditionCheck::Now)
    }

    /// Whether an activation that has begun can still be paid for.
    pub(super) fn begun_activation_can_pay(
        &self,
        player: vizier_core::PlayerId,
        activation: AbilityActivation,
        ability: &vizier_content_magic::AbilityDefinition,
    ) -> bool {
        self.activation_source_can_pay_at(player, activation, ability, ConditionCheck::Announced)
    }

    fn activation_source_can_pay_at(
        &self,
        player: vizier_core::PlayerId,
        activation: AbilityActivation,
        ability: &vizier_content_magic::AbilityDefinition,
        check: ConditionCheck,
    ) -> bool {
        let Some(source) = self.state.objects().get(activation.source) else {
            return false;
        };
        let Some(activation_definition) = ability.activation.as_ref() else {
            return false;
        };
        let Some(source_zone) = self.source_ability_zone(activation.source) else {
            return false;
        };
        let ability_zone = match source_zone {
            ZoneKind::Battlefield => vizier_content_magic::AbilityZone::Battlefield,
            ZoneKind::Graveyard => vizier_content_magic::AbilityZone::Graveyard,
            ZoneKind::Library => vizier_content_magic::AbilityZone::Library,
            ZoneKind::Hand => vizier_content_magic::AbilityZone::Hand,
            ZoneKind::Stack => vizier_content_magic::AbilityZone::Stack,
            ZoneKind::Exile => vizier_content_magic::AbilityZone::Exile,
            ZoneKind::Command => vizier_content_magic::AbilityZone::Command,
            ZoneKind::Ante => vizier_content_magic::AbilityZone::Ante,
        };
        if super::forecast::is_ability(ability)
            && !super::forecast::can_reveal(
                self,
                player,
                super::in_flight::InFlightSubject::ActivatedAbility(activation),
            )
        {
            return false;
        }
        if !ability.active_zones.zones.contains(&ability_zone) {
            return false;
        }
        let activation_player = match activation_definition.authority {
            ActivationAuthority::Controller => self
                .controller(activation.source)
                .or_else(|| self.owner(activation.source)),
            ActivationAuthority::SourceOwner => self.owner(activation.source),
            ActivationAuthority::AnyPlayer => Some(player),
            ActivationAuthority::AttachedController => self
                .rules_query()
                .attached_object(activation.source)
                .and_then(|attached| self.controller(attached)),
            ActivationAuthority::OpponentsOfSourceController => self
                .controller(activation.source)
                .or_else(|| self.owner(activation.source))
                .filter(|controller| {
                    self.rules_query()
                        .players_are_opponents(*controller, player)
                })
                .map(|_| player),
        };
        let other = activation_player != Some(player);
        if other
            && self
                .rules_query()
                .other_mana_permission(player, activation.source, ability)
                .is_none()
        {
            return false;
        }
        // Split second and a rule that stops activated abilities do not stop
        // a special action (rules 116.2 and 702.61b). Only a forbidden
        // action asks what it is.
        let prohibited = (!activation_definition.is_mana_ability
            && self.split_second_on_stack().unwrap_or(true))
            || self.activated_abilities_prohibited(activation.source, player)
            || self.activation_described_prohibited(
                player,
                activation.source,
                Some(activation_definition),
            );
        if prohibited && !self.pays_special_action(activation) {
            return false;
        }
        if super::morph::turn_up_keyword(self, activation).is_some()
            && super::object_change::prohibited(
                self.rules_query(),
                activation.source,
                vizier_rules::ObjectChange::TurnFaceUp,
            )
        {
            return false;
        }
        if matches!(
            activation_definition.dynamic_mana_cost,
            Some(
                ActivationManaCost::AttachedObjectManaCost
                    | ActivationManaCost::SourceObjectManaCost
                    | ActivationManaCost::SourceObjectManaValue
            )
        ) && self
            .activation_dynamic_mana_cost(activation.source, ability)
            .is_none()
        {
            return false;
        }
        if !self.activation_limits_hold_at(player, activation, ability, check)
            || !super::craft_activated::available(self, activation, ability)
        {
            return false;
        }
        if let Some(cost) = ability
            .activation
            .as_ref()
            .and_then(|activation| activation.source_counter_cost)
        {
            let amount = source
                .counters
                .get(&super::source_counter::kind_id(cost.counter))
                .copied()
                .unwrap_or(crate::state::GameInt::ZERO);
            if amount.get() < i64::from(cost.count) {
                return false;
            }
        }
        // Rules 101.2 and 701.21a: a cost that a rule forbids can't be paid.
        if activation_definition.source_disposition
            == vizier_content_magic::ActivationSourceDisposition::Sacrifice
            && self.cost_sacrifice_prohibited(
                player,
                super::in_flight::InFlightSubject::ActivatedAbility(activation),
                activation.source,
            )
        {
            return false;
        }
        let symbol = activation_definition.source_symbol_tap_state();
        if source_zone != ZoneKind::Battlefield {
            return matches!(
                source.role,
                ObjectRole::ZoneCard | ObjectRole::Emblem { .. }
            ) && symbol.is_none();
        }
        let ObjectRole::Permanent(permanent) = &source.role else {
            return false;
        };
        if permanent.phased_out {
            return false;
        }
        source_symbol_is_ready(symbol, permanent.tapped, || {
            !self.is_current_creature(activation.source)
                || self.symbol_costs_ready(
                    activation.source,
                    if other {
                        activation_player.unwrap_or(player)
                    } else {
                        player
                    },
                    None,
                )
        })
    }

    pub(super) fn append_activation_tracking(
        &self,
        player: vizier_core::PlayerId,
        selected: AbilityActivation,
        ability: &vizier_content_magic::AbilityDefinition,
        mutations: &mut Vec<MagicEventKind>,
    ) {
        let source = selected.source;
        super::craft_activated::append(self, selected, ability, mutations);
        let Some(activation) = &ability.activation else {
            return;
        };
        if activation.tracking == vizier_content_magic::ActivationTracking::None {
            return;
        }
        let duration = if activation.tracking.tracks_object_lifetime() {
            Duration::WhileSource(ObjectReference::Live(source))
        } else {
            Duration::UntilEndOfTurn(TurnIdRef {
                game: self.state.active_game_id(),
                flow: self.active_flow_id(),
                turn: self.active_flow().turn.turn,
            })
        };
        if let Some((origin, grant_duration)) = grant_origin::tracking(self, selected, ability) {
            let duration = grant_duration.unwrap_or(duration);
            let Some(object) = self.state.active_object(source) else {
                return;
            };
            let before = mutations
                .iter()
                .rev()
                .find_map(|event| match event {
                    MagicEventKind::ObjectDesignationsChanged { object, after, .. }
                        if *object == source =>
                    {
                        Some(after)
                    }
                    _ => None,
                })
                .unwrap_or(&object.designations)
                .clone();
            // Several mana sources may activate in one payment transaction. Pick
            // an unused occurrence even if an earlier activation used this ID.
            let mut id = DesignationOccurrenceId(self.state.next_transaction.0);
            while before.iter().any(|designation| designation.id == id) {
                id.0 = id.0.wrapping_add(1);
            }
            let mut after = before.clone();
            after.push(DesignationState {
                id,
                kind: GRANTED_ACTIVATION_MARKER,
                slot: 0,
                value: TypedValue::AbilityDefinition(ability.id),
                source: RulesSource::Object(origin),
                created_at: self.state.next_timestamp,
                duration,
            });
            mutations.push(MagicEventKind::ObjectDesignationsChanged {
                object: source,
                before,
                after,
            });
            return;
        }
        let before = mutations
            .iter()
            .rev()
            .find_map(|event| match event {
                MagicEventKind::PlayerDesignationsChanged {
                    game,
                    player: changed,
                    after,
                    ..
                } if *game == self.state.active_game_id() && *changed == player => Some(after),
                _ => None,
            })
            .unwrap_or(&self.player(player).expect("validated player").designations)
            .clone();
        // Several mana sources may activate in one payment transaction. Pick
        // an unused occurrence even if an earlier activation used this ID.
        let mut id = DesignationOccurrenceId(self.state.next_transaction.0);
        while before.iter().any(|designation| designation.id == id) {
            id.0 = id.0.wrapping_add(1);
        }
        let mut after = before.clone();
        after.push(DesignationState {
            id,
            kind: ACTIVATION_MARKER,
            slot: 0,
            value: TypedValue::AbilityDefinition(ability.id),
            source: RulesSource::Object(ObjectReference::Live(source)),
            created_at: self.state.next_timestamp,
            duration,
        });
        mutations.push(MagicEventKind::PlayerDesignationsChanged {
            game: self.state.active_game_id(),
            player,
            before,
            after,
        });
    }
}

/// An object that the cost moves is captured as it last existed (rule 608.2h):
/// the ability's source or its grantor can be what the cost sacrifices. Work
/// is one pass over the cost moves for each captured object.
fn read_as_paid(
    captured: &mut [TypedValue],
    last_known_count: usize,
    batches: &[Vec<ZoneChangeRequest>],
) -> Result<(), ActivationSourceCostError> {
    for value in captured {
        if let TypedValue::Object(ObjectReference::Live(object)) = value
            && let Some(paid) = source_cost_reference(*object, last_known_count, batches)?
        {
            *value = TypedValue::Object(paid);
        }
    }
    Ok(())
}

fn source_cost_reference(
    source: vizier_core::ObjectId,
    last_known_count: usize,
    batches: &[Vec<ZoneChangeRequest>],
) -> Result<Option<ObjectReference>, ActivationSourceCostError> {
    let mut moves = batches
        .iter()
        .flatten()
        .enumerate()
        .filter(|(_, request)| request.object == source);
    let Some((offset, _)) = moves.next() else {
        return Ok(None);
    };
    if moves.next().is_some() {
        return Err(ActivationSourceCostError::CannotPay);
    }
    let index = last_known_count
        .checked_add(offset)
        .and_then(|value| u32::try_from(value).ok())
        .ok_or(ActivationSourceCostError::Fault(EngineFault::ZoneChange))?;
    Ok(Some(ObjectReference::LastKnown(LastKnownId::from_index(
        index,
    ))))
}

/// Whether the activation removes X counters and X is zero.
fn removes_no_counter(choices: &StackChoices) -> bool {
    choices
        .variables
        .get(&crate::state::VariableId(0))
        .is_some_and(|amount| amount.get() == 0)
}

impl MagicEngine {
    /// Whether an announced mana ability still has to name its color. A
    /// payment of its cost names none, so it could never end.
    pub(super) fn mana_color_is_missing(
        &self,
        player: vizier_core::PlayerId,
        activation: AbilityActivation,
        choices: &StackChoices,
    ) -> bool {
        match self.effective_mana_ability_kind_choices_for(
            player,
            activation.source,
            activation.ability_ordinal,
        ) {
            Ok(kinds) => !removes_no_counter(choices) && !kinds.is_empty(),
            Err(_) => true,
        }
    }
}

#[cfg(test)]
pub(super) mod source_cost_reference_tests {
    use super::*;
    use crate::state::ZoneMoveReason;
    use vizier_core::ObjectId;

    fn retiring(object: ObjectId) -> ZoneChangeRequest {
        ZoneChangeRequest::retire(object).with_reason(ZoneMoveReason::Sacrifice)
    }

    pub(in crate::game) fn verify_self_sacrifice_uses_its_snapshot_after_earlier_cost_moves() {
        cost_mana_sources::tests::cost_moves_preserve_mana_properties_and_distinct_source_incarnations();
        let other = ObjectId::from_parts(1, 1);
        let source = ObjectId::from_parts(2, 1);
        let batches = vec![vec![retiring(other)], vec![retiring(source)]];
        assert_eq!(
            source_cost_reference(source, 3, &batches).unwrap(),
            Some(ObjectReference::LastKnown(LastKnownId::from_index(4)))
        );
        assert_eq!(source_cost_reference(source, 3, &[]).unwrap(), None);
    }
}

fn activation_costs_conflict(
    ability: &vizier_content_magic::AbilityDefinition,
    source: vizier_core::ObjectId,
    choices: &StackChoices,
    source_plan: &super::payment::ManaSourcePaymentPlan,
) -> bool {
    let leaves_as_cost = ability_disposes_source(ability);
    if leaves_as_cost
        && choices
            .ordered_objects
            .contains(&ObjectReference::Live(source))
    {
        return true;
    }
    let untaps_selected = matches!(
        ability.additional_costs.as_slice(),
        [vizier_content_magic::AdditionalCostDefinition::UntapPermanentCount { .. }]
    );
    (leaves_as_cost || untaps_selected)
        && source_plan
            .zone_change_batches
            .iter()
            .flatten()
            .any(|request| {
                leaves_as_cost && request.object == source
                    || untaps_selected
                        && choices
                            .ordered_objects
                            .contains(&ObjectReference::Live(request.object))
            })
}

/// Mana abilities with announcement choices use the ordinary activation path;
/// automatic payment can only use fully determined productions and costs.
#[must_use]
pub fn mana_ability_needs_activation(
    catalog: &vizier_content_magic::DefinitionCatalog,
    ability: &vizier_content_magic::AbilityDefinition,
) -> bool {
    // The activator announces an X of the mana cost (rule 602.2b).
    let announces_mana = || {
        ability
            .activation
            .as_ref()
            .and_then(|activation| activation.mana_cost)
            .and_then(|cost| catalog.cost(cost))
            .is_some_and(|cost| {
                cost.symbols
                    .contains(&vizier_content_magic::ManaSymbol::Variable)
            })
    };
    !ability.additional_costs.is_empty()
        || ability.mode_choice.is_some()
        || ability.activation_time_source_counter_payment().is_some()
        // No payment asks for an ability that waits for priority.
        || ability
            .activation
            .as_ref()
            .is_some_and(|activation| {
                activation.timing == vizier_content_magic::ActivationTiming::Instant
            })
        || announces_mana()
}

pub(super) fn source_symbol_is_ready(
    symbol: Option<bool>,
    currently_tapped: bool,
    ready: impl FnOnce() -> bool,
) -> bool {
    symbol.is_none_or(|requested| currently_tapped != requested && ready())
}

#[derive(Debug)]
pub(super) enum ActivationSourceCostError {
    CannotPay,
    Fault(EngineFault),
}

/// Production's instance identity for the ability on stack object `object`.
pub(in crate::game) fn ability_instance(object: vizier_core::ObjectId) -> AbilityInstanceId {
    AbilityInstanceId((u64::from(object.generation) << 32) | u64::from(object.slot))
}
