#[path = "additional_cost_chosen_discard.rs"]
mod chosen_discard;
use vizier_content_magic::{
    AdditionalCostDefinition, NumberExpr, NumberVariable, SubtypeId, TargetPredicate,
};
use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::evaluator::RuntimeQueries;
use super::{MagicEngine, ManaAbilityActivation};
use crate::state::{
    DiscardCause, GameInstanceId, LastKnownId, MagicEventKind, ObjectLocation, ObjectReference,
    ObjectRole, RegionPlacement, StackChoices, TargetRef, ZoneChangeRequest, ZoneKind,
    ZoneMoveReason,
};

#[path = "additional_cost_alternatives.rs"]
pub(super) mod alternatives;
#[path = "additional_cost_any_counters.rs"]
mod any_counters;
#[path = "additional_cost_any_number.rs"]
mod any_number;
#[path = "additional_cost_attached_sacrifice.rs"]
mod attached_sacrifice;
#[path = "additional_cost_attachment.rs"]
mod attachment;
#[path = "additional_cost_behold.rs"]
pub(super) mod behold;
#[path = "additional_cost_preflight.rs"]
mod preflight;
#[path = "additional_cost_sacrifice_or_pay.rs"]
pub(super) mod sacrifice_or_pay;
use super::keyword_action_blight;
#[path = "additional_cost_candidates.rs"]
mod candidates;
#[path = "additional_cost_choice_count.rs"]
mod choice_count;
#[path = "additional_cost_composite.rs"]
pub(super) mod composite;
#[path = "additional_cost_counted.rs"]
pub(super) mod counted;
#[path = "additional_cost_counter_removal.rs"]
mod counter_removal;
#[path = "additional_cost_craft.rs"]
pub(super) mod craft;
#[path = "additional_cost_crew.rs"]
mod crew;
#[path = "additional_cost_discard_x.rs"]
pub(super) mod discard_x;
#[path = "additional_cost_exiled.rs"]
pub(super) mod exiled;
#[path = "additional_cost_grantor.rs"]
pub(super) mod granted;
#[path = "additional_cost_library_bottom.rs"]
mod library_bottom;
#[path = "additional_cost_relation.rs"]
mod relation;
#[path = "additional_cost_source_counters.rs"]
mod source_counters;
pub(super) use choice_count::additional_cost_object_choice_count;
#[path = "additional_cost_collect_evidence.rs"]
pub(super) mod evidence;
#[cfg(test)]
#[path = "additional_cost_exile_tests.rs"]
mod exile_tests;
#[cfg(test)]
#[path = "additional_cost_face_down_tests.rs"]
mod face_down_tests;
#[path = "additional_cost_gain_life.rs"]
pub(super) mod gain_life;
#[path = "additional_cost_graveyard_exile.rs"]
mod graveyard_exile;
#[path = "additional_cost_graveyard_top.rs"]
mod graveyard_top;
#[path = "additional_cost_hand.rs"]
pub(super) mod hand;
#[path = "additional_cost_hand_exile.rs"]
mod hand_exile;
#[path = "additional_cost_land_tax.rs"]
pub(super) mod land_tax;
#[path = "additional_cost_library_top.rs"]
pub(super) mod library_top;
#[path = "additional_cost_life.rs"]
mod life;
#[path = "additional_cost_lock.rs"]
mod lock;
#[path = "additional_cost_ninjutsu.rs"]
mod ninjutsu;
#[path = "additional_cost_object.rs"]
mod object;
#[path = "additional_cost_passive.rs"]
mod passive;
#[path = "additional_cost_plan.rs"]
mod plan;
#[path = "additional_cost_prefix.rs"]
mod prefix;
#[path = "additional_cost_sacrifice.rs"]
mod sacrifice;
#[path = "additional_cost_single_sacrifice.rs"]
mod single_sacrifice;
#[path = "additional_cost_untap.rs"]
pub(super) mod untap;
#[path = "additional_cost_variable.rs"]
mod variable;

/// The object whose ability or spell is being paid for.
fn additional_cost_source_object(subject: super::in_flight::InFlightSubject) -> Option<ObjectId> {
    use super::in_flight::InFlightSubject as Subject;
    match subject {
        Subject::ActivatedAbility(activation) => Some(activation.source),
        Subject::Cast(object) | Subject::CastBack(object) => Some(object),
        Subject::PlayLand(_)
        | Subject::ResolutionAbility(_)
        | Subject::ResolutionSpell(_)
        | Subject::SpecialAction(_)
        | Subject::TurnUntap(_)
        | Subject::CombatDamage
        | Subject::CombatDamageAssignment
        | Subject::CombatDeclaration
        | Subject::ReturnEntry(_)
        | Subject::TurnBoundary
        | Subject::TriggerPlacement(_)
        | Subject::OpeningHand => None,
    }
}

pub(super) struct AdditionalCostPlan {
    pub(super) mutations: Vec<MagicEventKind>,
    pub(super) zone_change_batches: Vec<Vec<ZoneChangeRequest>>,
    pub(super) random_discards: Vec<super::random_discard::RandomDiscardInstruction>,
    pub(super) locked_choices: StackChoices,
}

pub(super) struct ChosenXCostRange {
    pub(super) minimum: i64,
    pub(super) maximum: i64,
    /// Costs tied to a permanent's mana value admit discrete X values.
    pub(super) values: Option<Vec<i64>>,
}

impl MagicEngine {
    /// A recipient-visible eligibility fact for the current payment request.
    /// The production cost validator owns the answer; an empty offer list alone
    /// cannot distinguish a paid cost from one with no possible completion.
    pub(super) fn payment_additional_costs_satisfied(&self, viewer: PlayerId) -> Option<bool> {
        let pending = self.in_flight.as_ref()?;
        if pending.address != self.rules_query().address()
            || self.decision_authority(pending.decision_player)? != viewer
        {
            return None;
        }
        let super::in_flight::InFlightStage::Payment(choices) = &pending.stage else {
            return None;
        };
        if let Some(life) = super::draw_choose_cards_pay_life::payment_life(self, pending.subject) {
            return Some(super::life_paid_mana::can_pay_life(
                self.rules_query(),
                pending.decision_player,
                u64::from(life),
            ));
        }
        Some(
            self.additional_costs_satisfied(pending.decision_player, pending.subject, choices)
                && !super::web_slinging::waiting_for_tap(self, choices)
                && untap::pending_taps(self, pending.subject, choices)
                    .is_none_or(|sources| sources.is_empty()),
        )
    }

    pub(super) fn subject_requires_cost_choice(
        &self,
        subject: super::in_flight::InFlightSubject,
    ) -> bool {
        matches!(subject, super::in_flight::InFlightSubject::Cast(object)
            if super::blitz::ability(self, object).is_some_and(|a| !a.additional_costs.is_empty()))
            || super::graveyard_power_cast::available(self, subject)
            || matches!(subject, super::in_flight::InFlightSubject::Cast(object)
                | super::in_flight::InFlightSubject::CastBack(object)
                if super::play_grant::offered_parts(self, object).next().is_some())
            || super::bargain::available(self, subject)
            || !super::replicate::available(self, subject).is_empty()
            || matches!(subject, super::in_flight::InFlightSubject::Cast(object)
                if self.owner(object).is_some_and(|owner| super::graveyard_discard::any_discard_permission(self, object, owner)))
            || matches!(subject, super::in_flight::InFlightSubject::Cast(object)
                if super::play_permission::added_costs(self, object, false, &StackChoices::default())
                    .iter()
                    .any(|cost| !matches!(cost, AdditionalCostDefinition::PayLife(_))))
            || (self.pack.has_assist() && super::payment::assist::intrinsic(self, subject))
            || super::teamwork::available(self, subject)
            || super::casualty::cost_for_subject(self, subject).is_some()
            || super::entwine::has_cost(self, subject)
            || super::casting_branch::has_cost(self, subject)
            || super::escalate::has_cost(self, subject)
            || matches!(subject, super::in_flight::InFlightSubject::Cast(object)
                if self.owner(object).is_some_and(|owner| super::escape::can_cast(self, object, owner)))
            || (self.pack.has_splice() && super::splice::available(self, subject))
            || self.buyback_cost(subject).is_some()
            || matches!(subject, super::in_flight::InFlightSubject::Cast(object)
                if super::sneak::cost_id(self, object).is_some())
            || matches!(subject, super::in_flight::InFlightSubject::Cast(object)
                if super::emerge::cost_id(self, object).is_some())
            || super::evoke::has_nonmana_cost(self, subject)
            // A flashback cost without mana still asks for its other parts
            // (CR 702.34a, 601.2h).
            || matches!(subject, super::in_flight::InFlightSubject::Cast(object)
                if super::flashback::face(self, object)
                    .is_some_and(|face| !face.flashback_additional_costs.is_empty()))
            || matches!(subject, super::in_flight::InFlightSubject::Cast(object)
            if self.card_definition(object).and_then(|definition| self.pack.default_face(definition))
                .is_some_and(|face| face.kicker_cost.is_some()
                    || !face.freerunning_additional_costs.is_empty()))
            || self.static_sacrifice_count(subject) > 0
            || matches!(subject, super::in_flight::InFlightSubject::Cast(object)
                if !super::surge::selected_costs(self, object).is_empty())
            // A combat declaration has a payment and no object.
            || subject
                .object_opt()
                .and_then(|object| super::offered_cost::elected(self, object))
                .is_some_and(|ability| {
                    self.pack
                        .catalog()
                        .ability(ability)
                        .is_some_and(|ability| !ability.additional_costs.is_empty())
                })
            // A mana ability with no mana cost is activated without a
            // payment unless a cost asks which card (Cadaverous Bloom).
            || matches!(subject, super::in_flight::InFlightSubject::ActivatedAbility(_))
                && self.ability_for_subject(subject).is_some_and(|ability| {
                    ability.additional_costs.iter().any(|cost| {
                        matches!(cost, AdditionalCostDefinition::ExileCardFromHand { .. })
                    })
                })
            || !super::keyword_offer::taken(self, subject)
                && self.ability_for_subject(subject).is_some_and(|ability| {
                ability.additional_costs.iter().any(|cost| {
                    matches!(
                        cost,
                        AdditionalCostDefinition::CollectEvidence(_)
                            | AdditionalCostDefinition::Counted { .. }
                            | AdditionalCostDefinition::ReturnUnblockedAttacker
                            | AdditionalCostDefinition::Behold { .. }
                            | AdditionalCostDefinition::SacrificePermanentOrPay { .. }
                            | AdditionalCostDefinition::SacrificePermanentOrPayMana { .. }
                            | AdditionalCostDefinition::CraftMaterials(_)
                            | AdditionalCostDefinition::Blight(_)
                            | AdditionalCostDefinition::RemoveCounters { .. }
                            | AdditionalCostDefinition::RemoveCountersExact { .. }
                            | AdditionalCostDefinition::RemoveAnyCounters { .. }
                            | AdditionalCostDefinition::DiscardMatching { .. }
                            | AdditionalCostDefinition::RevealCardsFromHand { .. }
                            | AdditionalCostDefinition::Alternatives { .. }
                            | AdditionalCostDefinition::RevealSourceReturnUnblockedAttacker
                            | AdditionalCostDefinition::SacrificeAttachedCreature
                            | AdditionalCostDefinition::SacrificePermanent(_)
                            | AdditionalCostDefinition::SacrificePermanentWithManaValue { .. }
                            | AdditionalCostDefinition::ExilePermanent(_)
                            | AdditionalCostDefinition::SacrificeAnotherPermanent(_)
                            | AdditionalCostDefinition::SacrificePermanents { .. }
                            | AdditionalCostDefinition::SacrificeAnyNumber(_)
                            | AdditionalCostDefinition::ReturnPermanentsToHand { .. }
                            | AdditionalCostDefinition::DiscardChosenCard
                            | AdditionalCostDefinition::PutHandCardOnLibraryTop
                            | AdditionalCostDefinition::DiscardPermanentsOfType { .. }
                            | AdditionalCostDefinition::SacrificeTokenSubtype(_)
                            | AdditionalCostDefinition::ExileXCardsFromYourGraveyard
                            | AdditionalCostDefinition::BlightX
                            | AdditionalCostDefinition::DiscardXCards(_)
                            | AdditionalCostDefinition::ExileCardsFromYourGraveyard { .. }
                            | AdditionalCostDefinition::ExileCardsFromSingleGraveyard { .. }
                            | AdditionalCostDefinition::ExileTopCardOfYourGraveyard
                            | AdditionalCostDefinition::ExileTopTypedCardOfYourGraveyard(_)
                            | AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard { .. }
                            | AdditionalCostDefinition::GraveyardCardsToLibraryBottom { .. }
                            | AdditionalCostDefinition::PutOpponentExiledCardIntoGraveyard
                            | AdditionalCostDefinition::PutExiledWithSourceIntoGraveyard { .. }
                            | AdditionalCostDefinition::TapPermanent(_)
                            | AdditionalCostDefinition::TapPermanentCount { .. }
                            | AdditionalCostDefinition::TapCreaturesTotalPower { .. }
                            | AdditionalCostDefinition::DiscardCard { .. }
                    )
                })
            })
    }

    pub(super) fn additional_costs_have_completion(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
    ) -> bool {
        if self.additional_costs_satisfied(player, subject, choices) {
            return true;
        }
        let costs = self
            .additional_costs_for_subject(subject, choices)
            .unwrap_or_default();
        match costs.as_slice() {
            [AdditionalCostDefinition::CollectEvidence(requirement)] => {
                return evidence::has_completion(self, player, subject, *requirement, choices);
            }
            [cost @ AdditionalCostDefinition::RemoveCounters { .. }]
                if !counter_removal::has_capacity(self, player, cost, choices) =>
            {
                return false;
            }
            [
                AdditionalCostDefinition::RemoveCountersExact {
                    predicate,
                    counter,
                    count,
                },
            ] if counter_removal::maximum(self, player, &costs[0])
                .is_none_or(|maximum| maximum < i64::from(*count)) =>
            {
                return false;
            }
            [cost @ AdditionalCostDefinition::RemoveAnyCounters { .. }] => {
                return any_counters::has_capacity(
                    self,
                    player,
                    subject,
                    cost,
                    choices.counter_picks(),
                );
            }
            [AdditionalCostDefinition::Behold { quality, .. }] => {
                return behold::has_completion(self, player, subject, *quality, choices);
            }
            [
                cost @ (AdditionalCostDefinition::SacrificePermanentOrPay { .. }
                | AdditionalCostDefinition::SacrificePermanentOrPayMana { .. }
                | AdditionalCostDefinition::Alternatives { .. }),
            ] => {
                return sacrifice_or_pay::completion(self, player, subject, cost, choices)
                    .is_some();
            }
            [AdditionalCostDefinition::TapCreaturesTotalPower { minimum_power, .. }] => {
                return crew::has_completion(self, player, subject, *minimum_power, choices);
            }
            [AdditionalCostDefinition::CraftMaterials(recipe)] => {
                return !craft::pending(self, player, subject, recipe, choices).is_empty();
            }
            _ => {}
        }
        if composite::owns(self, subject, &costs) {
            if !composite::has_completion(self, player, subject, &costs, choices) {
                return false;
            }
            if self.static_sacrifice_count(subject) == 0 {
                return true;
            }
        }
        let static_count = self.static_sacrifice_count(subject);
        let Some(printed_count) =
            additional_cost_object_choice_count(&costs, choices, static_count)
        else {
            return false;
        };
        let Some(maximum) = printed_count.checked_add(static_count) else {
            return false;
        };
        if choices.ordered_objects.len() >= maximum {
            return false;
        }
        if choices.ordered_objects.len() >= printed_count {
            return self
                .complete_static_sacrifices(player, subject, choices, printed_count)
                .is_some();
        }
        if let [
            AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard {
                count,
                color,
                exclude_source,
            },
        ] = costs.as_slice()
        {
            let Some(expected) = self.graveyard_top_colored(
                player,
                subject.object(),
                *count,
                *color,
                *exclude_source,
            ) else {
                return false;
            };
            if !candidates::top_colored_prefix_matches(&expected, &choices.ordered_objects) {
                return false;
            }
            let mut complete = choices.clone();
            complete.ordered_objects.extend(
                expected[choices.ordered_objects.len()..]
                    .iter()
                    .copied()
                    .map(ObjectReference::Live),
            );
            return self
                .complete_static_sacrifices(player, subject, &complete, printed_count)
                .is_some();
        }
        let pending = self.pending_additional_cost_objects(player, subject, choices);
        let remaining_printed = printed_count - choices.ordered_objects.len();
        if let Some(complete) = preflight::counted_cost_has_completion(
            self,
            player,
            subject,
            choices,
            &costs,
            &pending,
            (remaining_printed, static_count),
        ) {
            return complete;
        }
        pending.into_iter().any(|object| {
            let mut prospective = choices.clone();
            prospective
                .ordered_objects
                .push(ObjectReference::Live(object));
            self.complete_static_sacrifices(
                player,
                subject,
                &prospective,
                prospective.ordered_objects.len(),
            )
            .is_some()
        })
    }

    pub(super) fn additional_costs_satisfied(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
    ) -> bool {
        if !relation::holds(self, subject, choices) {
            return false;
        }
        if let Some(costs) = composite::resolution_parts(self, subject) {
            return composite::satisfied(self, player, subject, costs, choices);
        }
        if matches!(
            subject,
            super::in_flight::InFlightSubject::ResolutionAbility(_)
                | super::in_flight::InFlightSubject::ResolutionSpell(_)
        ) {
            return true;
        }
        if super::replicate::energy::plan(self, player, subject, choices, &[]).is_none() {
            return false;
        }
        let static_count = self.static_sacrifice_count(subject);
        let Some(costs) = self.additional_costs_for_subject(subject, choices) else {
            if static_count == 0 {
                return choices.ordered_objects.is_empty();
            }
            return self.static_sacrifices_match(player, subject, &[], &choices.ordered_objects);
        };
        if let [AdditionalCostDefinition::CollectEvidence(requirement)] = costs.as_slice() {
            return evidence::satisfied(self, player, subject, *requirement, choices);
        }
        if let [AdditionalCostDefinition::CraftMaterials(recipe)] = costs.as_slice() {
            return self.static_sacrifice_count(subject) == 0
                && craft::satisfied(self, player, subject, recipe, choices);
        }
        if let [AdditionalCostDefinition::SacrificeAnyNumber(predicate)] = costs.as_slice() {
            return any_number::choices_satisfied(
                self,
                player,
                subject,
                predicate,
                static_count,
                choices,
            );
        }
        if let [AdditionalCostDefinition::TapCreaturesTotalPower { minimum_power, .. }] =
            costs.as_slice()
        {
            return crew::choices_satisfied(
                self,
                player,
                subject,
                *minimum_power,
                static_count,
                choices,
            );
        }
        let Some(printed_count) =
            additional_cost_object_choice_count(&costs, choices, static_count)
        else {
            return false;
        };
        let Some(expected) = printed_count.checked_add(static_count) else {
            return false;
        };
        if choices.ordered_objects.len() != expected {
            return false;
        }
        let mut printed_choices = choices.clone();
        printed_choices.ordered_objects.truncate(printed_count);
        let printed_satisfied = if let [
            cost @ AdditionalCostDefinition::RemoveSourceCounters { .. },
        ] = costs.as_slice()
        {
            source_counters::plan(self, player, subject, cost, &printed_choices, &[]).is_some()
        } else {
            self.printed_additional_costs_satisfied(player, subject, &costs, &printed_choices)
        };
        if !printed_satisfied || static_count == 0 {
            return printed_satisfied;
        }
        // A witness that stays can also be sacrificed to another cost.
        let excluded = if matches!(
            costs.as_slice(),
            [AdditionalCostDefinition::Behold { exiled: false, .. }]
        ) {
            &[]
        } else {
            &choices.ordered_objects[..printed_count]
        };
        self.static_sacrifices_match(
            player,
            subject,
            excluded,
            &choices.ordered_objects[printed_count..],
        )
    }

    fn printed_additional_costs_satisfied(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        costs: &[AdditionalCostDefinition],
        choices: &StackChoices,
    ) -> bool {
        if chosen_discard::is_group(costs) {
            return chosen_discard::satisfied(self, player, subject, costs.len(), choices);
        }
        if let [cost @ AdditionalCostDefinition::Alternatives { .. }] = costs {
            return alternatives::satisfied(self, player, subject, cost, choices);
        }
        if composite::is_composite(costs) {
            return composite::satisfied(self, player, subject, costs, choices);
        }
        match (costs, choices.ordered_objects.as_slice()) {
            ([AdditionalCostDefinition::CollectEvidence(minimum)], _) => {
                evidence::satisfied(self, player, subject, *minimum, choices)
            }
            (
                [
                    cost @ (AdditionalCostDefinition::SacrificeGrantingObject
                    | AdditionalCostDefinition::UnattachGrantingObject
                    | AdditionalCostDefinition::TapGrantingObject
                    | AdditionalCostDefinition::ExileGrantingObject),
                ],
                [],
            ) => granted::can_pay(self, player, subject, cost),
            ([AdditionalCostDefinition::ForecastReveal { .. }], []) => {
                super::forecast::can_reveal(self, player, subject)
            }
            (
                [
                    cost @ (AdditionalCostDefinition::SacrificeCreaturePowerAtLeast(_)
                    | AdditionalCostDefinition::SacrificeAttachedCreature),
                ],
                [ObjectReference::Live(object)],
            ) => {
                self.additional_cost_object_matches(player, subject, cost, *object, choices)
                    && !self.selected_mana_activation_disposes(*object)
            }
            ([cost @ AdditionalCostDefinition::RemoveCounters { .. }], _) => {
                counter_removal::satisfied(self, player, cost, choices)
            }
            ([cost @ AdditionalCostDefinition::RemoveCountersExact { count, .. }], objects)
                if usize::from(*count) == objects.len() =>
            {
                counter_removal::satisfied(self, player, cost, choices)
            }
            (
                [AdditionalCostDefinition::Behold { quality, .. }],
                [ObjectReference::Live(object)],
            ) => behold::matches(self, player, subject, *quality, *object),
            (
                [
                    AdditionalCostDefinition::Behold {
                        or_pay,
                        grants_flash,
                        ..
                    },
                ],
                [],
            ) => {
                or_pay.is_some()
                    || (*grants_flash
                        && (self.sorcery_timing(player)
                            || self.flash_permitted(player, subject.object(), None)))
            }
            (
                [
                    AdditionalCostDefinition::ReturnUnblockedAttacker
                    | AdditionalCostDefinition::RevealSourceReturnUnblockedAttacker,
                ],
                [ObjectReference::Live(object)],
            ) => {
                self.unblocked_attacker_cost_matches(player, subject, *object)
                    && !self.selected_mana_activation_disposes(*object)
            }
            (
                [AdditionalCostDefinition::SacrificeArtifactEnchantmentOrToken],
                [ObjectReference::Live(object)],
            ) => {
                super::bargain::matches(self, player, *object)
                    && !self.selected_mana_activation_disposes(*object)
            }
            (
                [
                    AdditionalCostDefinition::SacrificePermanent(predicate)
                    | AdditionalCostDefinition::SacrificePermanentOrPay { predicate, .. }
                    | AdditionalCostDefinition::SacrificePermanentOrPayMana { predicate, .. },
                ],
                [ObjectReference::Live(object)],
            ) => {
                self.sacrifice_cost_object_matches(player, subject, predicate, *object)
                    && !self.selected_mana_activation_disposes(*object)
            }
            (
                [
                    AdditionalCostDefinition::SacrificePermanentWithManaValue {
                        predicate,
                        mana_value,
                    },
                ],
                [ObjectReference::Live(object)],
            ) => {
                self.sacrifice_cost_object_matches(player, subject, predicate, *object)
                    && self.additional_cost_mana_value_matches(*object, mana_value, choices)
                    && !self.selected_mana_activation_disposes(*object)
            }
            (
                [AdditionalCostDefinition::ExilePermanent(predicate)],
                [ObjectReference::Live(object)],
            ) => self.exile_cost_object_matches(player, subject, predicate, *object),
            (
                [AdditionalCostDefinition::SacrificeAnotherPermanent(predicate)],
                [ObjectReference::Live(object)],
            ) => {
                self.sacrifice_another_cost_object_matches(player, subject, predicate, *object)
                    && !self.selected_mana_activation_disposes(*object)
            }
            ([AdditionalCostDefinition::SacrificePermanents { predicate, count }], choices)
                if choices.len() == usize::from(*count) =>
            {
                choices.iter().enumerate().all(|(index, reference)| {
                    matches!(reference, ObjectReference::Live(object)
                        if self.sacrifice_cost_object_matches(player, subject, predicate, *object)
                            && !self.selected_mana_activation_disposes(*object)
                            && !choices[..index].contains(reference))
                })
            }
            ([cost @ AdditionalCostDefinition::ReturnPermanentsToHand { count, .. }], objects)
                if evaluate_number(count, choices)
                    .and_then(|count| usize::try_from(count).ok())
                    == Some(objects.len()) =>
            {
                self.return_cost_objects_match(player, subject, cost, choices)
            }
            (costs, []) if passive::satisfied_without_objects(costs) => true,
            (
                [
                    AdditionalCostDefinition::ExileCardsFromYourGraveyard {
                        count,
                        card_types,
                        exclude_source,
                    },
                ],
                choices,
            ) => self.exile_graveyard_cost_objects_satisfied(
                *count,
                card_types,
                choices,
                Some((player, exclude_source.then_some(subject.object()))),
            ),
            (
                [
                    AdditionalCostDefinition::DiscardPermanentsOfType { count, .. }
                    | AdditionalCostDefinition::DiscardMatching { count, .. }
                    | AdditionalCostDefinition::RevealCardsFromHand { count, .. },
                ],
                objects,
            ) if usize::from(*count) == objects.len() => {
                objects.iter().enumerate().all(|(index, reference)| {
                    matches!(reference, ObjectReference::Live(object)
                        if self.additional_cost_object_matches(
                            player,
                            subject,
                            &costs[0],
                            *object,
                            choices,
                        ) && !objects[..index].contains(reference))
                })
            }
            (
                [AdditionalCostDefinition::ExileCardsFromSingleGraveyard { count, card_types }],
                choices,
            ) => self.exile_graveyard_cost_objects_satisfied(*count, card_types, choices, None),
            (
                [
                    AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard {
                        count,
                        color,
                        exclude_source,
                    },
                ],
                objects,
            ) => self
                .graveyard_top_colored(player, subject.object(), *count, *color, *exclude_source)
                .is_some_and(|expected| {
                    objects.len() == expected.len()
                        && candidates::top_colored_prefix_matches(&expected, objects)
                }),
            (
                [AdditionalCostDefinition::PutOpponentExiledCardIntoGraveyard],
                [ObjectReference::Live(object)],
            ) => exiled::matches(self, player, *object),
            (
                [AdditionalCostDefinition::PutExiledWithSourceIntoGraveyard { creature }],
                [ObjectReference::Live(object)],
            ) => exiled::with_source(self, subject.object(), *creature).contains(object),
            (
                [
                    AdditionalCostDefinition::ExileTopCardOfYourGraveyard
                    | AdditionalCostDefinition::ExileTopTypedCardOfYourGraveyard(_),
                ],
                [ObjectReference::Live(object)],
            ) => self.additional_cost_object_matches(player, subject, &costs[0], *object, choices),
            (
                [AdditionalCostDefinition::GraveyardCardsToLibraryBottom { count, source }],
                objects,
            ) => self.library_bottom_cost_satisfied(player, subject, (*count, *source), objects),
            (
                [AdditionalCostDefinition::SacrificeTokenSubtype(subtype)],
                [ObjectReference::Live(object)],
            ) => {
                self.sacrifice_token_cost_object_matches(player, subject, *subtype, *object)
                    && !self.selected_mana_activation_disposes(*object)
            }
            ([AdditionalCostDefinition::Blight(amount)], [ObjectReference::Live(object)]) => {
                keyword_action_blight::matches(self, player, *amount, *object)
            }
            ([AdditionalCostDefinition::ExertSource], []) => super::exert::can_pay(self, subject),
            ([cost @ AdditionalCostDefinition::RemoveAnyCounters { .. }], []) => {
                any_counters::satisfied(self, player, subject, cost, choices.counter_picks())
            }
            ([cost @ AdditionalCostDefinition::PutSourceCounters { .. }], []) => {
                source_counters::plan(self, player, subject, cost, choices, &[]).is_some()
            }
            ([AdditionalCostDefinition::TapAttachedPermanent], []) => {
                self.untapped_attachment_for_cost(subject).is_some()
            }
            (
                [AdditionalCostDefinition::TapPermanent(predicate)],
                [ObjectReference::Live(object)],
            ) => self.tap_cost_object_matches(player, subject, predicate, *object),
            ([AdditionalCostDefinition::TapPermanentCount { count, predicate }], objects)
                if usize::from(*count) == objects.len() =>
            {
                objects.iter().enumerate().all(|(index, reference)| {
                    matches!(reference, ObjectReference::Live(object)
                        if self.tap_cost_object_matches(player, subject, predicate, *object)
                            && !objects[..index].contains(reference))
                })
            }
            ([AdditionalCostDefinition::UntapPermanentCount { count, predicate }], objects) => {
                untap::can_reserve(self, player, subject, *count, predicate, objects)
            }
            ([AdditionalCostDefinition::MoveLibraryTop { count, .. }], []) => {
                library_top::payable(self, player, *count)
            }
            ([AdditionalCostDefinition::DiscardLastCardDrawnThisTurn], []) => {
                self.last_card_drawn_this_turn(player).is_some()
            }
            ([AdditionalCostDefinition::DiscardRandomCards(count)], []) => {
                // The spell or source itself is no card to discard.
                *count > 0
                    && self
                        .objects_in(self.location(ZoneKind::Hand, Some(player)))
                        .iter()
                        .filter(|card| **card != subject.object())
                        .count()
                        >= usize::from(*count)
            }
            ([AdditionalCostDefinition::GainLife { recipient, amount }], []) => gain_life::plan(
                self,
                player,
                recipient,
                amount,
                choices.cost_recipient(),
                std::iter::empty(),
            )
            .is_some(),
            ([AdditionalCostDefinition::EachOtherPlayerGainsLife(amount)], []) => {
                gain_life::others(self, player, *amount, &std::iter::empty()).is_some()
            }
            ([AdditionalCostDefinition::PayPlayerCounters { counter, count }], []) => {
                *counter == vizier_content_magic::CounterKind::Energy
                    && *count > 0
                    && super::player_counter_cost::plan(
                        self,
                        player,
                        *counter,
                        &[u64::from(*count)],
                        &[],
                    )
                    .is_some()
            }
            ([AdditionalCostDefinition::PayLife(count)], []) => {
                life::satisfied(self, player, subject, count, choices)
            }
            (
                [AdditionalCostDefinition::DiscardCard { color, nonmatching }],
                [ObjectReference::Live(object)],
            ) => self.colored_discard_cost_object_matches(player, *color, *nonmatching, *object),
            (
                [AdditionalCostDefinition::PutHandCardOnLibraryTop],
                [ObjectReference::Live(object)],
            ) => chosen_discard::eligible(self, player, subject, *object),
            (
                [
                    AdditionalCostDefinition::ExileCardFromHand {
                        color,
                        mana_value_x,
                        count: 1,
                    },
                ],
                [ObjectReference::Live(object)],
            ) => {
                self.hand_exile_cost_matches(player, subject, *color, *object)
                    && self.hand_exile_value_matches(*mana_value_x, *object, choices)
            }
            _ => false,
        }
    }

    pub(super) fn pending_sacrifice_objects(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
    ) -> Vec<ObjectId> {
        let static_count = self.static_sacrifice_count(subject);
        let Some(costs) = self.additional_costs_for_subject(subject, choices) else {
            return if static_count == 0 {
                Vec::new()
            } else {
                self.static_sacrifice_options(player, subject, &[], &choices.ordered_objects)
            };
        };
        if let [AdditionalCostDefinition::Behold { quality, .. }] = costs.as_slice() {
            return behold::pending_objects(self, player, subject, *quality, choices);
        }
        if let [
            cost @ (AdditionalCostDefinition::SacrificePermanentOrPay { .. }
            | AdditionalCostDefinition::SacrificePermanentOrPayMana { .. }
            | AdditionalCostDefinition::Alternatives { .. }),
        ] = costs.as_slice()
        {
            return sacrifice_or_pay::pending_objects(self, player, subject, cost, choices);
        }
        if let [AdditionalCostDefinition::CollectEvidence(requirement)] = costs.as_slice() {
            return evidence::pending(self, player, subject, *requirement, choices);
        }
        if let [AdditionalCostDefinition::CraftMaterials(recipe)] = costs.as_slice() {
            return craft::pending(self, player, subject, recipe, choices);
        }
        if let [AdditionalCostDefinition::SacrificeAnyNumber(predicate)] = costs.as_slice() {
            return any_number::pending_objects(self, player, subject, predicate, choices);
        }
        if matches!(
            costs.as_slice(),
            [AdditionalCostDefinition::TapCreaturesTotalPower { .. }]
        ) {
            return crew::pending_objects(self, player, subject, choices);
        }
        let index = choices.ordered_objects.len();
        let Some(printed_count) = additional_cost_object_choice_count(
            &costs,
            choices,
            self.static_sacrifice_count(subject),
        ) else {
            return Vec::new();
        };
        if index < printed_count && composite::owns(self, subject, &costs) {
            return composite::candidates(self, player, subject, &costs, choices);
        }
        let objects = if index < printed_count {
            if let [cost @ AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard { .. }] =
                costs.as_slice()
            {
                return self.pending_printed_cost_candidates(player, subject, choices, cost);
            }
            if let [
                cost @ (AdditionalCostDefinition::RemoveCounters { .. }
                | AdditionalCostDefinition::RemoveCountersExact { .. }),
            ] = costs.as_slice()
            {
                return counter_removal::objects(self, player, cost, choices);
            }
            let cost = if costs.len() == 1
                && matches!(
                    costs.first(),
                    Some(
                        AdditionalCostDefinition::SacrificePermanents { .. }
                            | AdditionalCostDefinition::TapPermanentCount { .. }
                            | AdditionalCostDefinition::UntapPermanentCount { .. }
                    )
                ) {
                &costs[0]
            } else {
                let Some(cost) = costs.get(index) else {
                    return Vec::new();
                };
                cost
            };
            match cost {
                AdditionalCostDefinition::CollectEvidence(_) => {
                    evidence::candidates(self, player, choices)
                }
                AdditionalCostDefinition::Blight(_)
                | AdditionalCostDefinition::SacrificeCreaturePowerAtLeast(_)
                | AdditionalCostDefinition::SacrificeAttachedCreature
                | AdditionalCostDefinition::SacrificeArtifactEnchantmentOrToken
                | AdditionalCostDefinition::SacrificePermanent(_)
                | AdditionalCostDefinition::SacrificePermanentWithManaValue { .. }
                | AdditionalCostDefinition::SacrificeAnotherPermanent(_)
                | AdditionalCostDefinition::SacrificePermanents { .. }
                | AdditionalCostDefinition::SacrificeTokenSubtype(_) => self
                    .objects_in(self.location(ZoneKind::Battlefield, None))
                    .iter()
                    .copied()
                    .filter(|object| {
                        self.additional_cost_object_matches(player, subject, cost, *object, choices)
                    })
                    .filter(|object| {
                        !self.selected_mana_activation_disposes(*object)
                            && !choices
                                .ordered_objects
                                .contains(&ObjectReference::Live(*object))
                    })
                    .collect(),
                AdditionalCostDefinition::ExilePermanent(predicate) => self
                    .objects_in(match predicate {
                        TargetPredicate::SourceControllerZoneCards { zone, .. }
                        | TargetPredicate::ZoneCards { zone, .. }
                            if *zone == vizier_content_magic::AbilityZone::Graveyard =>
                        {
                            self.location(ZoneKind::Graveyard, Some(player))
                        }
                        _ => self.location(ZoneKind::Battlefield, None),
                    })
                    .iter()
                    .copied()
                    .filter(|object| {
                        self.exile_cost_object_matches(player, subject, predicate, *object)
                    })
                    .filter(|object| {
                        !choices
                            .ordered_objects
                            .contains(&ObjectReference::Live(*object))
                    })
                    .collect(),
                AdditionalCostDefinition::TapPermanent(predicate)
                | AdditionalCostDefinition::TapPermanentCount { predicate, .. } => self
                    .objects_in(self.location(ZoneKind::Battlefield, None))
                    .iter()
                    .copied()
                    .filter(|object| {
                        self.tap_cost_object_matches(player, subject, predicate, *object)
                    })
                    .filter(|object| {
                        !choices
                            .ordered_objects
                            .contains(&ObjectReference::Live(*object))
                    })
                    .collect(),
                AdditionalCostDefinition::UntapPermanentCount { predicate, .. } => {
                    untap::candidates(self, player, subject, predicate, choices)
                }
                AdditionalCostDefinition::DiscardChosenCard
                | AdditionalCostDefinition::PutHandCardOnLibraryTop => {
                    chosen_discard::candidates(self, player, subject, choices)
                }
                AdditionalCostDefinition::ReturnPermanentsToHand { .. } => self
                    .objects_in(self.location(ZoneKind::Battlefield, None))
                    .iter()
                    .copied()
                    .filter(|object| {
                        self.additional_cost_object_matches(player, subject, cost, *object, choices)
                    })
                    .filter(|object| {
                        !choices
                            .ordered_objects
                            .contains(&ObjectReference::Live(*object))
                    })
                    .collect(),
                _ => Vec::new(),
            }
        } else if index < printed_count + static_count {
            self.static_sacrifice_options(
                player,
                subject,
                &choices.ordered_objects[..printed_count],
                &choices.ordered_objects[printed_count..],
            )
        } else {
            Vec::new()
        };
        objects.into_iter().collect()
    }

    /// The objects that the payer can choose next.
    pub(super) fn pending_additional_cost_objects(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
    ) -> Vec<ObjectId> {
        let offered = self.objects_that_each_pay(player, subject, choices, false);
        relation::narrow(self, subject, choices, offered)
    }

    /// A complete payment names all its objects at once (601.2h). The payer
    /// needs an offer for every required card. A staged selection still has
    /// to take the next card in order, and the final plan checks the sequence.
    pub(super) fn payment_object_offers(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
    ) -> Vec<ObjectId> {
        let offered = self.objects_that_each_pay(player, subject, choices, true);
        relation::narrow(self, subject, choices, offered)
    }

    /// The objects that each meet the cost by themselves.
    fn objects_that_each_pay(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
        whole_payment: bool,
    ) -> Vec<ObjectId> {
        if let Some(objects) = super::graveyard_power_cast::pending(self, player, subject, choices)
        {
            return objects;
        }
        let Some(costs) = self.additional_costs_for_subject(subject, choices) else {
            return self.pending_sacrifice_objects(player, subject, choices);
        };
        if let [AdditionalCostDefinition::CollectEvidence(requirement)] = costs.as_slice() {
            return evidence::pending(self, player, subject, *requirement, choices);
        }
        if let [AdditionalCostDefinition::CraftMaterials(recipe)] = costs.as_slice() {
            return craft::pending(self, player, subject, recipe, choices);
        }
        if let [AdditionalCostDefinition::Behold { quality, .. }] = costs.as_slice() {
            return behold::pending_objects(self, player, subject, *quality, choices);
        }
        let Some(printed_count) = additional_cost_object_choice_count(
            &costs,
            choices,
            self.static_sacrifice_count(subject),
        ) else {
            return Vec::new();
        };
        if choices.ordered_objects.len() >= printed_count {
            return self.pending_sacrifice_objects(player, subject, choices);
        }
        if whole_payment
            && let [
                AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard {
                    count,
                    color,
                    exclude_source,
                },
            ] = costs.as_slice()
        {
            let Some(mut expected) = self.graveyard_top_colored(
                player,
                subject.object(),
                *count,
                *color,
                *exclude_source,
            ) else {
                return Vec::new();
            };
            if !candidates::top_colored_prefix_matches(&expected, &choices.ordered_objects) {
                return Vec::new();
            }
            return expected.split_off(choices.ordered_objects.len());
        }
        if composite::owns(self, subject, &costs) {
            return composite::candidates(self, player, subject, &costs, choices);
        }
        if let [
            AdditionalCostDefinition::ExileCardsFromYourGraveyard {
                count,
                card_types,
                exclude_source,
            },
        ] = costs.as_slice()
        {
            return self.pending_exile_graveyard_objects(
                *count,
                card_types,
                choices,
                Some((player, exclude_source.then_some(subject.object()))),
            );
        }
        if let [AdditionalCostDefinition::ExileCardsFromSingleGraveyard { count, card_types }] =
            costs.as_slice()
        {
            return self.pending_exile_graveyard_objects(*count, card_types, choices, None);
        }
        if matches!(
            costs.as_slice(),
            [AdditionalCostDefinition::PutOpponentExiledCardIntoGraveyard]
        ) {
            if !choices.ordered_objects.is_empty() {
                return Vec::new();
            }
            return exiled::candidates(self, player);
        }
        if let [AdditionalCostDefinition::PutExiledWithSourceIntoGraveyard { creature }] =
            costs.as_slice()
        {
            if !choices.ordered_objects.is_empty() {
                return Vec::new();
            }
            return exiled::with_source(self, subject.object(), *creature);
        }
        if let [cost @ AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard { .. }] =
            costs.as_slice()
        {
            return self.pending_printed_cost_candidates(player, subject, choices, cost);
        }
        if let [AdditionalCostDefinition::ExileTopTypedCardOfYourGraveyard(card_type)] =
            costs.as_slice()
        {
            if !choices.ordered_objects.is_empty() {
                return Vec::new();
            }
            return self
                .graveyard_top_of_type(player, *card_type)
                .into_iter()
                .collect();
        }
        if matches!(
            costs.as_slice(),
            [AdditionalCostDefinition::ExileTopCardOfYourGraveyard]
        ) {
            if !choices.ordered_objects.is_empty() {
                return Vec::new();
            }
            return self
                .graveyard_top_object(player)
                .filter(|object| self.exile_graveyard_object_matches(*object, &[], None, None))
                .into_iter()
                .collect();
        }
        if let [AdditionalCostDefinition::GraveyardCardsToLibraryBottom { count, source }] =
            costs.as_slice()
        {
            return self.library_bottom_cost_candidates(player, (*count, *source), choices);
        }
        if let [
            cost @ (AdditionalCostDefinition::DiscardPermanentsOfType { .. }
            | AdditionalCostDefinition::DiscardMatching { .. }),
        ] = costs.as_slice()
        {
            return self.pending_typed_discard_objects(player, subject, cost, choices);
        }
        if matches!(
            costs.as_slice(),
            [AdditionalCostDefinition::TapCreaturesTotalPower { .. }]
        ) {
            return crew::pending_objects(self, player, subject, choices);
        }
        if matches!(
            costs.as_slice(),
            [AdditionalCostDefinition::TapPermanentCount { .. }
                | AdditionalCostDefinition::UntapPermanentCount { .. }]
        ) {
            return self.pending_sacrifice_objects(player, subject, choices);
        }
        let cost = if costs.len() == 1
            && matches!(
                costs.first(),
                Some(
                    AdditionalCostDefinition::RemoveCounters { .. }
                        | AdditionalCostDefinition::RemoveCountersExact { .. }
                        | AdditionalCostDefinition::SacrificePermanents { .. }
                        | AdditionalCostDefinition::ReturnPermanentsToHand { .. }
                        | AdditionalCostDefinition::RevealCardsFromHand { .. }
                )
            ) {
            &costs[0]
        } else {
            &costs[choices.ordered_objects.len()]
        };
        self.pending_printed_cost_candidates(player, subject, choices, cost)
    }

    pub(super) fn selected_mana_activation_disposes(&self, object: ObjectId) -> bool {
        self.in_flight.as_ref().is_some_and(|in_flight| {
            in_flight
                .activated_mana_abilities
                .iter()
                .any(|activation| self.mana_activation_disposes_object(*activation, object))
        })
    }

    fn source_is_selected_additional_sacrifice(&self, object: ObjectId) -> bool {
        self.selected_additional_cost_objects()
            .contains(&ObjectReference::Live(object))
    }

    /// Objects this in-flight payment has already committed to an additional
    /// cost. Payment answers that read them must key their memos on it.
    pub(super) fn selected_additional_cost_objects(&self) -> &[ObjectReference] {
        self.in_flight
            .as_ref()
            .and_then(|in_flight| match &in_flight.stage {
                super::in_flight::InFlightStage::Payment(choices) => {
                    Some(choices.ordered_objects.as_slice())
                }
                _ => None,
            })
            .unwrap_or_default()
    }

    fn mana_activation_disposes_source(&self, activation: ManaAbilityActivation) -> bool {
        self.effective_mana_ability_definition(activation.source, activation.ability_ordinal)
            .and_then(|ability| ability.activation.as_ref())
            .is_some_and(|cost| cost.source_disposition.leaves_battlefield())
    }

    pub(super) fn mana_activation_disposes_object(
        &self,
        activation: ManaAbilityActivation,
        object: ObjectId,
    ) -> bool {
        activation.sacrifice == Some(object)
            || (activation.source == object && self.mana_activation_disposes_source(activation))
    }

    pub(super) fn mana_source_compatible_with_additional_cost(
        &self,
        activation: ManaAbilityActivation,
    ) -> bool {
        if activation
            .sacrifice
            .is_some_and(|object| self.source_is_selected_additional_sacrifice(object))
        {
            return false;
        }
        if !self.source_is_selected_additional_sacrifice(activation.source) {
            return true;
        }
        if self.mana_activation_disposes_object(activation, activation.source) {
            return false;
        }
        if self.in_flight.as_ref().is_some_and(|cursor| {
            self.ability_for_subject(cursor.subject)
                .is_some_and(|ability| {
                    matches!(
                        ability.additional_costs.as_slice(),
                        [AdditionalCostDefinition::UntapPermanentCount { .. }]
                    )
                })
        }) {
            return self.mana_source_keeps_untap_cost(activation, activation.source);
        }
        let tap_cost = self.in_flight.as_ref().is_some_and(|cursor| {
            let alternative_tap = matches!(cursor.subject,
            super::in_flight::InFlightSubject::Cast(object)
                if super::surge::selected_costs(self, object).iter().any(|cost| matches!(
                    cost,
                    AdditionalCostDefinition::TapPermanent(_)
                        | AdditionalCostDefinition::TapPermanentCount { .. }
                )));
            let harmonize = match &cursor.stage {
                super::in_flight::InFlightStage::Payment(choices) => {
                    super::graveyard_power_cast::selected_tap(self, cursor.subject, choices)
                        == Some(activation.source)
                }
                _ => false,
            };
            harmonize
                || alternative_tap
                || self
                    .ability_for_subject(cursor.subject)
                    .is_some_and(|ability| {
                        ability.additional_costs.iter().any(|cost| {
                            let cost = if let AdditionalCostDefinition::Counted { each, .. } = cost
                            {
                                each
                            } else {
                                cost
                            };
                            matches!(
                                cost,
                                AdditionalCostDefinition::TapPermanent(_)
                                    | AdditionalCostDefinition::TapPermanentCount { .. }
                            )
                        })
                    })
        });
        !tap_cost || self.mana_source_compatible_with_cost_tap(activation)
    }

    pub(super) fn mana_source_compatible_with_cost_tap(
        &self,
        activation: ManaAbilityActivation,
    ) -> bool {
        self.effective_mana_ability_definition(activation.source, activation.ability_ordinal)
            .and_then(|ability| ability.activation.as_ref())
            .is_none_or(|cost| !cost.taps_source && !cost.source_disposition.leaves_battlefield())
    }

    /// A permanent that pays a sacrifice: one that a cost can name and that
    /// no rule keeps from being sacrificed (rule 701.21a).
    fn sacrifice_cost_object_matches(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        predicate: &vizier_content_magic::TargetPredicate,
        object: ObjectId,
    ) -> bool {
        use super::in_flight::InFlightSubject as Subject;
        // A payment that a resolving spell or ability asks for is one that it
        // causes (rule 101.2). The cost of a cast or an activation is not.
        let can = if matches!(
            subject,
            Subject::ResolutionAbility(_) | Subject::ResolutionSpell(_)
        ) {
            super::forbidden_change::can_sacrifice
        } else {
            super::forbidden_change::can_be_sacrificed
        };
        self.controlled_cost_object_matches(player, subject, predicate, object)
            && can(self.rules_query(), object)
            && !self.cost_sacrifice_prohibited(player, subject, object)
    }

    /// A permanent of the player that a cost can name.
    pub(in crate::game) fn controlled_cost_object_matches(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        predicate: &vizier_content_magic::TargetPredicate,
        object: ObjectId,
    ) -> bool {
        self.controller(object) == Some(player)
            && self.state.objects().get(object).is_some_and(|state| {
                matches!(&state.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
            })
            && self.additional_cost_predicate_matches(player, subject, predicate, object)
    }

    fn sacrifice_another_cost_object_matches(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        predicate: &vizier_content_magic::TargetPredicate,
        object: ObjectId,
    ) -> bool {
        self.additional_cost_source(subject)
            .is_none_or(|(_, source)| source != ObjectReference::Live(object))
            && self.sacrifice_cost_object_matches(player, subject, predicate, object)
    }

    pub(in crate::game) fn tap_cost_object_matches(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        predicate: &vizier_content_magic::TargetPredicate,
        object: ObjectId,
    ) -> bool {
        self.controlled_cost_object_matches(player, subject, predicate, object)
            && self.state.objects().get(object).is_some_and(|state| {
                matches!(&state.role, ObjectRole::Permanent(permanent) if !permanent.tapped)
            })
            && !self.activation_taps_cost_object(subject, object)
    }

    /// A source can pay either its own `{T}` cost or an additional tap cost,
    /// but it cannot satisfy both with one tap.
    fn activation_taps_cost_object(
        &self,
        subject: super::in_flight::InFlightSubject,
        object: ObjectId,
    ) -> bool {
        self.additional_cost_source(subject)
            .is_some_and(|(_, source)| source == ObjectReference::Live(object))
            && self
                .ability_for_subject(subject)
                .and_then(|ability| ability.activation.as_ref())
                .is_some_and(|activation| activation.taps_source)
    }

    fn additional_cost_predicate_matches(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        predicate: &vizier_content_magic::TargetPredicate,
        object: ObjectId,
    ) -> bool {
        if let TargetPredicate::ObjectMatching {
            domain,
            predicate,
            inputs,
        } = predicate
        {
            // The payer is "you" (602.2). The source is an identity, so
            // "another" still excludes it, and the others stay eligible,
            // after it leaves the battlefield during payment (400.7).
            let source = additional_cost_source_object(subject).map(ObjectReference::Live);
            let substitutions = source
                .as_ref()
                .map(|source| super::text_words::substitutions(self, source))
                .unwrap_or_default();
            return super::query::target_object_matches(
                self.rules_query(),
                player,
                source.as_ref(),
                object,
                (*domain, predicate, inputs),
                &substitutions,
            );
        }
        let Some((source_controller, source)) = self.additional_cost_source(subject) else {
            // A payment at resolution has no paying object. "You" is the payer
            // there (rule 118.12a).
            if matches!(predicate, TargetPredicate::PermanentCharacteristics { .. }) {
                return super::query::permanent_characteristics_match(
                    self.rules_query(),
                    object,
                    predicate,
                    Some(player),
                    None,
                );
            }
            return super::query::predicate_matches(
                self,
                predicate,
                player,
                None,
                &TargetRef::Object(object),
            );
        };
        super::query::cost_object_matches(self, predicate, source_controller, &source, object)
    }

    fn additional_cost_source(
        &self,
        subject: super::in_flight::InFlightSubject,
    ) -> Option<(PlayerId, ObjectReference)> {
        let source = additional_cost_source_object(subject)?;
        let controller = self.controller(source).or_else(|| self.owner(source))?;
        Some((controller, ObjectReference::Live(source)))
    }

    fn sacrifice_token_cost_object_matches(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        subtype: SubtypeId,
        object: ObjectId,
    ) -> bool {
        self.rules_query()
            .object_is_token(&ObjectReference::Live(object))
            == Some(true)
            && self.sacrifice_cost_object_matches(
                player,
                subject,
                &TargetPredicate::PermanentSubtypes(vec![subtype]),
                object,
            )
    }

    fn static_sacrifice_cost_plan(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
        preceding_zone_changes: usize,
    ) -> Option<AdditionalCostPlan> {
        if !self.static_sacrifices_match(player, subject, &[], &choices.ordered_objects) {
            return None;
        }
        let mut zone_change_batches = Vec::new();
        let mut locked_choices = choices.clone();
        for (index, reference) in choices.ordered_objects.iter().enumerate() {
            let ObjectReference::Live(object) = reference else {
                return None;
            };
            let owner = self.owner(*object)?;
            zone_change_batches.push(vec![
                self.additional_cost_move(*object, owner)
                    .with_reason(ZoneMoveReason::Sacrifice),
            ]);
            let lki_index = self
                .state
                .last_known
                .len()
                .checked_add(preceding_zone_changes)?
                .checked_add(index)?;
            locked_choices.ordered_objects[index] =
                ObjectReference::LastKnown(LastKnownId::from_index(u32::try_from(lki_index).ok()?));
        }
        Some(AdditionalCostPlan {
            mutations: Vec::new(),
            zone_change_batches,
            random_discards: Vec::new(),
            locked_choices,
        })
    }

    fn exile_cost_object_matches(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        predicate: &vizier_content_magic::TargetPredicate,
        object: ObjectId,
    ) -> bool {
        let Some(state) = self.state.objects().get(object) else {
            return false;
        };
        let graveyard = self.location(ZoneKind::Graveyard, Some(player));
        let battlefield = self.location(ZoneKind::Battlefield, None);
        let expected_location = match predicate {
            TargetPredicate::SourceControllerZoneCards { zone, .. }
                if *zone == vizier_content_magic::AbilityZone::Graveyard =>
            {
                graveyard
            }
            TargetPredicate::ZoneCards { zone, .. }
                if *zone == vizier_content_magic::AbilityZone::Graveyard =>
            {
                graveyard
            }
            _ => battlefield,
        };
        let expects_permanent = matches!(
            predicate,
            TargetPredicate::SourceControllerPermanentTypes(_)
                | TargetPredicate::PermanentTypes(_)
                | TargetPredicate::PermanentCharacteristics { .. }
                | TargetPredicate::PermanentTypeColors { .. }
                | TargetPredicate::PermanentSubtypes(_)
                | TargetPredicate::PermanentWithoutSubtypes(_)
        );
        // A predicate of an exile cost can describe a permanent. The payer
        // controls it (rule 602.2).
        let described_permanent = expected_location == battlefield
            && matches!(predicate, TargetPredicate::ObjectMatching { .. });
        if described_permanent
            && !self
                .rules_query()
                .current_characteristics_shared(object)
                .is_ok_and(|current| current.controller == Some(player))
        {
            return false;
        }
        let role_matches = if expects_permanent || described_permanent {
            matches!(
                &state.role,
                ObjectRole::Permanent(permanent) if !permanent.phased_out
            )
        } else {
            matches!(&state.role, ObjectRole::ZoneCard)
        };
        state.location == expected_location
            && role_matches
            && self.additional_cost_predicate_matches(player, subject, predicate, object)
    }

    pub(super) fn additional_cost_plan(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
        preceding_zone_changes: usize,
        preceding_mutations: &[MagicEventKind],
    ) -> Option<AdditionalCostPlan> {
        if choices.collect_evidence().is_some_and(|(_, cards)| {
            cards
                .iter()
                .any(|card| choices.ordered_objects.contains(card))
        }) {
            return None;
        }
        let mut plan = self.additional_cost_plan_without_evidence(
            player,
            subject,
            choices,
            preceding_zone_changes,
            preceding_mutations,
        )?;
        let mut prior = preceding_mutations.to_vec();
        prior.extend(plan.mutations.iter().cloned());
        plan.mutations.extend(super::replicate::energy::plan(
            self, player, subject, choices, &prior,
        )?);
        if matches!(
            subject,
            super::in_flight::InFlightSubject::Cast(_)
                | super::in_flight::InFlightSubject::CastBack(_)
        ) {
            super::collect_evidence_cast::lock(
                self,
                player,
                subject,
                &mut plan.locked_choices,
                &mut plan.zone_change_batches,
                preceding_zone_changes,
            )?;
        }
        Some(plan)
    }

    fn additional_cost_plan_without_evidence(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
        preceding_zone_changes: usize,
        preceding_mutations: &[MagicEventKind],
    ) -> Option<AdditionalCostPlan> {
        if !self.additional_costs_satisfied(player, subject, choices) {
            return None;
        }
        let Some(costs) = self.additional_costs_for_subject(subject, choices) else {
            return self.plan_without_ability(player, subject, choices, preceding_zone_changes);
        };
        if let [AdditionalCostDefinition::CraftMaterials(_)] = costs.as_slice() {
            return craft::plan(self, choices, preceding_zone_changes);
        }
        if let [AdditionalCostDefinition::SacrificeAnyNumber(predicate)] = costs.as_slice() {
            return any_number::plan(
                self,
                player,
                subject,
                predicate,
                self.static_sacrifice_count(subject),
                choices,
                preceding_zone_changes,
            );
        }
        if let [AdditionalCostDefinition::TapCreaturesTotalPower { minimum_power, .. }] =
            costs.as_slice()
        {
            return crew::plan(
                self,
                player,
                subject,
                *minimum_power,
                self.static_sacrifice_count(subject),
                choices,
                preceding_zone_changes,
            );
        }
        self.plan_printed_additional_cost(
            player,
            subject,
            choices,
            preceding_zone_changes,
            preceding_mutations,
        )
    }

    fn plan_without_ability(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
        preceding_zone_changes: usize,
    ) -> Option<AdditionalCostPlan> {
        if self.static_sacrifice_count(subject) > 0 {
            return self.static_sacrifice_cost_plan(
                player,
                subject,
                choices,
                preceding_zone_changes,
            );
        }
        Some(AdditionalCostPlan {
            mutations: Vec::new(),
            zone_change_batches: Vec::new(),
            random_discards: Vec::new(),
            locked_choices: choices.clone(),
        })
    }

    fn append_static_sacrifice_costs(
        &self,
        choices: &StackChoices,
        printed_count: usize,
        preceding_zone_changes: usize,
        requests: &mut Vec<Vec<ZoneChangeRequest>>,
        locked_choices: &mut StackChoices,
    ) -> Option<()> {
        for (offset, reference) in choices.ordered_objects[printed_count..].iter().enumerate() {
            let ObjectReference::Live(object) = reference else {
                return None;
            };
            let owner = self.owner(*object)?;
            let prior_moves = requests.iter().map(Vec::len).sum::<usize>();
            requests.push(vec![
                self.additional_cost_move(*object, owner)
                    .with_reason(ZoneMoveReason::Sacrifice),
            ]);
            let lki_index = self
                .state
                .last_known
                .len()
                .checked_add(preceding_zone_changes)?
                .checked_add(prior_moves)?;
            locked_choices.ordered_objects[printed_count + offset] =
                ObjectReference::LastKnown(LastKnownId::from_index(u32::try_from(lki_index).ok()?));
        }
        Some(())
    }

    fn last_drawn_discard_request(&self, player: PlayerId) -> Option<Vec<ZoneChangeRequest>> {
        let object = self.last_card_drawn_this_turn(player)?;
        Some(vec![
            self.additional_cost_move(object, self.owner(object)?)
                .with_reason(ZoneMoveReason::Discard(DiscardCause::Cost)),
        ])
    }

    fn append_tap_permanent_count_mutations(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        predicate: &TargetPredicate,
        printed_objects: &[ObjectReference],
        preceding_mutations: &[MagicEventKind],
        mutations: &mut Vec<MagicEventKind>,
    ) -> Option<()> {
        for reference in printed_objects {
            let ObjectReference::Live(object) = reference else {
                return None;
            };
            if !self.tap_cost_object_matches(player, subject, predicate, *object) {
                return None;
            }
            let ObjectRole::Permanent(before) = &self.state.objects().get(*object)?.role else {
                return None;
            };
            let before = preceding_mutations
                .iter()
                .rev()
                .find_map(|mutation| match mutation {
                    MagicEventKind::PermanentChanged {
                        object: changed,
                        after,
                        ..
                    } if changed == object => Some(after),
                    _ => None,
                })
                .unwrap_or(before);
            if before.tapped {
                return None;
            }
            let mut after = before.clone();
            after.set_tapped(true, self.state.next_timestamp);
            mutations.push(MagicEventKind::PermanentChanged {
                object: *object,
                before: before.clone(),
                after,
                tapped_by: Some(player),
            });
        }
        Some(())
    }

    fn untapped_attachment_for_cost(
        &self,
        subject: super::in_flight::InFlightSubject,
    ) -> Option<ObjectId> {
        let super::in_flight::InFlightSubject::ActivatedAbility(activation) = subject else {
            return None;
        };
        let object = self.rules_query().attached_object(activation.source)?;
        self.can_still_tap_for_cost(object).then_some(object)
    }

    /// Whether this permanent can still be tapped to pay a cost (rules 118.3
    /// and 701.26a). One that a mana ability of this payment taps is spent.
    fn can_still_tap_for_cost(&self, object: ObjectId) -> bool {
        let Some(ObjectRole::Permanent(permanent)) =
            self.state.objects().get(object).map(|state| &state.role)
        else {
            return false;
        };
        !permanent.tapped
            && !permanent.phased_out
            && self.in_flight.as_ref().is_none_or(|pending| {
                pending
                    .activated_mana_abilities
                    .iter()
                    .all(|mana| mana.source != object)
            })
    }

    fn additional_cost_move(&self, object: ObjectId, owner: PlayerId) -> ZoneChangeRequest {
        ZoneChangeRequest::move_to(
            object,
            self.state.active_game_id(),
            self.location(ZoneKind::Graveyard, Some(owner)),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )
    }

    fn additional_cost_return_move(&self, object: ObjectId, owner: PlayerId) -> ZoneChangeRequest {
        ZoneChangeRequest::move_to(
            object,
            self.state.active_game_id(),
            self.location(ZoneKind::Hand, Some(owner)),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )
    }

    fn additional_cost_library_top_move(
        &self,
        object: ObjectId,
        owner: PlayerId,
    ) -> ZoneChangeRequest {
        ZoneChangeRequest::move_to(
            object,
            self.state.active_game_id(),
            self.location(ZoneKind::Library, Some(owner)),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )
    }

    fn additional_cost_exile_move(&self, object: ObjectId) -> ZoneChangeRequest {
        ZoneChangeRequest::move_to(
            object,
            self.state.active_game_id(),
            self.location(ZoneKind::Exile, None),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )
    }

    fn last_card_drawn_this_turn(&self, player: PlayerId) -> Option<ObjectId> {
        super::turn_history::last_drawn_this_turn(self.rules_query(), player)
    }
}

include!("additional_cost_values.rs");

impl MagicEngine {
    /// The counters that the payment in flight can name next, for a cost
    /// that takes counters of any kind (CR 601.2h).
    pub(in crate::game) fn pending_counter_picks(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
    ) -> Vec<crate::state::CounterPick> {
        self.additional_costs_for_subject(subject, choices)
            .iter()
            .flatten()
            .find(|cost| matches!(cost, AdditionalCostDefinition::RemoveAnyCounters { .. }))
            .map_or_else(Vec::new, |cost| {
                any_counters::offers(self, player, subject, cost, choices.counter_picks())
            })
    }

    /// The counter picks that complete a payment without a choice.
    pub(in crate::game) fn forced_counter_picks(
        &self,
        player: PlayerId,
        subject: super::in_flight::InFlightSubject,
        choices: &StackChoices,
    ) -> Vec<crate::state::CounterPick> {
        self.additional_costs_for_subject(subject, choices)
            .iter()
            .flatten()
            .find(|cost| matches!(cost, AdditionalCostDefinition::RemoveAnyCounters { .. }))
            .map_or_else(Vec::new, |cost| {
                any_counters::forced(self, player, subject, cost, choices.counter_picks())
            })
    }
}
