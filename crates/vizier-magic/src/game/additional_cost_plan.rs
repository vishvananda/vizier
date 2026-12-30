#[path = "additional_cost_plan_card_capture.rs"]
mod card_capture;
#[path = "additional_cost_plan_choice_count.rs"]
mod choice_count;
#[path = "additional_cost_plan_discard.rs"]
mod discard;
#[path = "additional_cost_plan_zone_moves.rs"]
mod zone_moves;
use super::super::paid_flash;
use super::keyword_action_blight as blight;
use super::{
    AdditionalCostDefinition, AdditionalCostPlan, DiscardCause, LastKnownId, MagicEngine,
    MagicEventKind, ObjectReference, PlayerId, StackChoices, ZoneChangeRequest, ZoneMoveReason,
    life_payment_mutation, sacrifice,
};

use super::super::random_discard::RandomDiscardInstruction as Random;

impl MagicEngine {
    fn quoted_printed_objects<'a>(
        &self,
        player: PlayerId,
        subject: super::super::in_flight::InFlightSubject,
        costs: &[AdditionalCostDefinition],
        choices: &'a StackChoices,
    ) -> Option<(usize, &'a [ObjectReference])> {
        // The commit owner validates completeness before calling this shared
        // planner. A quote may instead contain only a validated choice prefix.
        let expected = choice_count::quoted(self, player, subject, costs, choices)?;
        let printed_count = expected.min(choices.ordered_objects.len());
        let printed_objects = &choices.ordered_objects[..printed_count];
        if let [
            AdditionalCostDefinition::ExileTopColoredCardsFromYourGraveyard {
                count,
                color,
                exclude_source,
            },
        ] = costs
        {
            let ordered = self.graveyard_top_colored(
                player,
                subject.object(),
                *count,
                *color,
                *exclude_source,
            )?;
            if ordered.len() != usize::from(*count)
                || printed_objects.len() > ordered.len()
                || !printed_objects
                    .iter()
                    .zip(ordered)
                    .all(|(reference, id)| *reference == ObjectReference::Live(id))
            {
                return None;
            }
        }
        Some((expected, printed_objects))
    }

    pub(super) fn plan_printed_additional_cost(
        &self,
        player: PlayerId,
        subject: super::super::in_flight::InFlightSubject,
        choices: &StackChoices,
        preceding_zone_changes: usize,
        preceding_mutations: &[MagicEventKind],
    ) -> Option<AdditionalCostPlan> {
        let costs = self.additional_costs_for_subject(subject, choices)?;
        let (expected, printed_objects) =
            self.quoted_printed_objects(player, subject, &costs, choices)?;
        let printed_count = printed_objects.len();
        let (mut mutations, mut requests, mut random_discards) =
            (Vec::new(), Vec::new(), Vec::new());
        let mut locked_choices = paid_flash::timing_choices(self, subject, choices).into_owned();
        // The plan below reads the named counters; the stack object does not.
        locked_choices.clear_counter_picks();
        match costs.as_slice() {
            // A list of several parts, or a resolution payment's own list.
            costs
                if super::composite::resolution_parts(self, subject).is_some()
                    || super::composite::is_composite(costs)
                        && !super::passive::needs_no_plan(costs) =>
            {
                super::composite::plan(
                    self,
                    player,
                    subject,
                    costs,
                    choices,
                    printed_objects,
                    preceding_mutations,
                    &mut mutations,
                    &mut random_discards,
                    &mut sacrifice::PlanContext {
                        preceding_zone_changes,
                        requests: &mut requests,
                        locked_choices: &mut locked_choices,
                    },
                )?;
            }
            [
                cost @ (AdditionalCostDefinition::PutSourceCounters { .. }
                | AdditionalCostDefinition::RemoveSourceCounters { .. }
                | AdditionalCostDefinition::RemoveCounters { .. }
                | AdditionalCostDefinition::RemoveCountersExact { .. }),
            ] => {
                super::source_counters::append(
                    self,
                    player,
                    subject,
                    cost,
                    choices,
                    preceding_mutations,
                    &mut mutations,
                )?;
            }
            [cost @ AdditionalCostDefinition::RemoveAnyCounters { .. }] => {
                super::any_counters::append(
                    self,
                    player,
                    subject,
                    cost,
                    choices.counter_picks(),
                    preceding_mutations,
                    &mut mutations,
                )?;
            }
            costs if super::passive::needs_no_plan(costs) => {}
            [AdditionalCostDefinition::CraftMaterials(_)] => {
                return super::craft::plan(self, choices, preceding_zone_changes);
            }
            _ if expected > 0 && printed_objects.is_empty() => {}
            [cost @ AdditionalCostDefinition::Alternatives { .. }] => {
                super::alternatives::plan(
                    self,
                    player,
                    subject,
                    cost,
                    choices,
                    printed_objects,
                    preceding_mutations,
                    &mut mutations,
                    &mut sacrifice::PlanContext {
                        preceding_zone_changes,
                        requests: &mut requests,
                        locked_choices: &mut locked_choices,
                    },
                )?;
            }
            [
                AdditionalCostDefinition::SacrificePermanentOrPay { .. }
                | AdditionalCostDefinition::SacrificePermanentOrPayMana { .. },
            ] if printed_count == 0 => {}
            [cost] if super::single_sacrifice::is_cost(cost) => {
                zone_moves::append_single_sacrifice(
                    self,
                    player,
                    subject,
                    choices,
                    printed_objects,
                    cost,
                    &mut sacrifice::PlanContext {
                        preceding_zone_changes,
                        requests: &mut requests,
                        locked_choices: &mut locked_choices,
                    },
                )?;
            }
            [
                AdditionalCostDefinition::ReturnUnblockedAttacker
                | AdditionalCostDefinition::RevealSourceReturnUnblockedAttacker,
            ] => {
                let request = self.lock_unblocked_attacker_cost(
                    player,
                    subject,
                    printed_objects,
                    preceding_zone_changes,
                    &mut locked_choices,
                )?;
                requests.push(vec![request]);
            }
            [
                cost @ (AdditionalCostDefinition::CollectEvidence(_)
                | AdditionalCostDefinition::ReturnPermanentsToHand { .. }
                | AdditionalCostDefinition::ExileCardsFromSingleGraveyard { .. }
                | AdditionalCostDefinition::ExileTopCardOfYourGraveyard
                | AdditionalCostDefinition::ExileTopTypedCardOfYourGraveyard(_)
                | AdditionalCostDefinition::ExileCardsFromYourGraveyard { .. }
                | AdditionalCostDefinition::GraveyardCardsToLibraryBottom { .. }),
            ] => {
                zone_moves::append(
                    self,
                    player,
                    subject,
                    choices,
                    printed_objects,
                    cost,
                    &mut sacrifice::PlanContext {
                        preceding_zone_changes,
                        requests: &mut requests,
                        locked_choices: &mut locked_choices,
                    },
                )?;
            }
            [AdditionalCostDefinition::SacrificeGrantingObject] => {
                requests.push(vec![super::granted::sacrifice(self, player, subject)?]);
            }
            [AdditionalCostDefinition::TapGrantingObject] => {
                mutations.push(super::granted::tap(self, player, subject)?);
            }
            [AdditionalCostDefinition::ExileGrantingObject] => {
                requests.push(vec![super::granted::exile(self, subject)?]);
            }
            [AdditionalCostDefinition::UnattachGrantingObject] => {
                mutations.push(super::granted::unattach(self, subject)?);
            }
            [AdditionalCostDefinition::RevealCardsFromHand { count, .. }] => {
                // A quote can hold only some of the choices.
                if printed_objects.len() == usize::from(*count) {
                    let reveals = printed_objects
                        .iter()
                        .map(|reference| {
                            if let ObjectReference::Live(object) = reference {
                                Some((player, *object))
                            } else {
                                None
                            }
                        })
                        .collect::<Option<Vec<_>>>()?;
                    mutations.extend(
                        crate::game::entry_payment::reveal_events(self, subject.object(), &reveals)
                            .ok()?,
                    );
                }
            }
            [AdditionalCostDefinition::PutExiledWithSourceIntoGraveyard { creature }] => {
                // A quote can hold no choice yet.
                if !printed_objects.is_empty() {
                    let allowed = super::exiled::with_source(self, subject.object(), *creature);
                    let (request, last_known) = super::exiled::plan(
                        self,
                        |object| allowed.contains(&object),
                        printed_objects,
                        preceding_zone_changes,
                    )?;
                    requests.push(vec![request]);
                    locked_choices.ordered_objects[0] = ObjectReference::LastKnown(last_known);
                }
            }
            [AdditionalCostDefinition::PutOpponentExiledCardIntoGraveyard] => {
                // A quote can hold no choice yet.
                if !printed_objects.is_empty() {
                    let (request, last_known) = super::exiled::plan(
                        self,
                        |object| super::exiled::matches(self, player, object),
                        printed_objects,
                        preceding_zone_changes,
                    )?;
                    requests.push(vec![request]);
                    locked_choices.ordered_objects[0] = ObjectReference::LastKnown(last_known);
                }
            }
            [AdditionalCostDefinition::Behold { exiled: true, .. }] => {
                // A quote can hold no choice yet.
                if let Some(ObjectReference::Live(object)) = printed_objects.first() {
                    let index = self
                        .state
                        .last_known
                        .len()
                        .checked_add(preceding_zone_changes)?;
                    let last_known = LastKnownId::from_index(u32::try_from(index).ok()?);
                    requests.push(vec![self.additional_cost_exile_move(*object)]);
                    locked_choices.ordered_objects[0] = ObjectReference::LastKnown(last_known);
                }
            }
            [AdditionalCostDefinition::ExilePermanent(_)] => {
                let (request, last_known) = self.plan_exile_permanent_cost(
                    player,
                    subject,
                    choices,
                    printed_objects,
                    &costs[0],
                    preceding_zone_changes,
                )?;
                requests.push(vec![request]);
                locked_choices.ordered_objects[0] = ObjectReference::LastKnown(last_known);
            }
            [AdditionalCostDefinition::SacrificePermanents { predicate, .. }] => {
                let mut plan = sacrifice::PlanContext {
                    preceding_zone_changes,
                    requests: &mut requests,
                    locked_choices: &mut locked_choices,
                };
                sacrifice::plan_objects(
                    self,
                    player,
                    subject,
                    printed_objects,
                    predicate,
                    &mut plan,
                )?;
            }
            costs if discard::accepts(costs) => {
                super::lock::append_batch(
                    &mut requests,
                    &mut locked_choices,
                    self.plan_typed_discard_cost(
                        player,
                        subject,
                        choices,
                        printed_objects,
                        &costs[0],
                        preceding_zone_changes,
                    )?,
                );
            }
            [
                AdditionalCostDefinition::TapPermanent(predicate)
                | AdditionalCostDefinition::TapPermanentCount { predicate, .. },
            ] => {
                self.append_tap_permanent_count_mutations(
                    player,
                    subject,
                    predicate,
                    printed_objects,
                    preceding_mutations,
                    &mut mutations,
                )?;
            }
            [AdditionalCostDefinition::UntapPermanentCount { .. }] => {
                super::untap::append(self, printed_objects, preceding_mutations, &mut mutations)?;
            }
            [AdditionalCostDefinition::DiscardLastCardDrawnThisTurn] => {
                requests.push(self.last_drawn_discard_request(player)?);
            }
            [AdditionalCostDefinition::DiscardRandomCards(count)] => {
                random_discards.push(Random::cost(player, *count));
            }
            [AdditionalCostDefinition::Blight(amount)] => {
                blight::plan(self, player, *amount, printed_objects, &mut mutations)?;
            }
            [AdditionalCostDefinition::ExertSource] => {
                self.plan_exert_source_cost(subject, player, &mut mutations)?;
            }
            [AdditionalCostDefinition::TapAttachedPermanent] => {
                mutations.push(super::attachment::plan(self, subject, player)?);
                locked_choices.ordered_objects.push(ObjectReference::Live(
                    self.untapped_attachment_for_cost(subject)?,
                ));
            }
            [cost @ AdditionalCostDefinition::GainLife { .. }] => {
                super::gain_life::append(
                    self,
                    player,
                    cost,
                    choices.cost_recipient(),
                    preceding_mutations,
                    &mut mutations,
                )?;
            }
            [AdditionalCostDefinition::EachOtherPlayerGainsLife(amount)] => {
                let gained = super::gain_life::others(
                    self,
                    player,
                    *amount,
                    &preceding_mutations.iter().chain(mutations.iter()),
                )?;
                mutations.extend(gained);
            }
            [AdditionalCostDefinition::PayPlayerCounters { counter, count }] => {
                if *counter != vizier_content_magic::CounterKind::Energy || *count == 0 {
                    return None;
                }
                mutations.extend(super::super::player_counter_cost::plan(
                    self,
                    player,
                    *counter,
                    &[u64::from(*count)],
                    preceding_mutations,
                )?);
            }
            [AdditionalCostDefinition::PayLife(count)] => {
                mutations.extend(self.printed_life_payment(
                    player,
                    subject,
                    count,
                    choices,
                    preceding_mutations,
                )?);
            }
            [
                AdditionalCostDefinition::DiscardCard { .. }
                | AdditionalCostDefinition::ExileCardFromHand { .. }
                | AdditionalCostDefinition::PutHandCardOnLibraryTop,
            ] => {
                self.plan_card_capture(
                    player,
                    subject,
                    printed_objects,
                    &costs[0],
                    &mut sacrifice::PlanContext {
                        preceding_zone_changes,
                        requests: &mut requests,
                        locked_choices: &mut locked_choices,
                    },
                )?;
            }
            [] => {}
            _ => return None,
        }
        self.append_static_sacrifice_costs(
            choices,
            printed_count,
            preceding_zone_changes,
            &mut requests,
            &mut locked_choices,
        )?;
        super::behold::lock_reused_witness(&costs, choices, &mut locked_choices, printed_count);
        Some(AdditionalCostPlan {
            mutations,
            zone_change_batches: requests,
            random_discards,
            locked_choices,
        })
    }

    pub(super) fn printed_life_payment(
        &self,
        player: PlayerId,
        subject: super::super::in_flight::InFlightSubject,
        count: &vizier_content_magic::NumberExpr,
        choices: &StackChoices,
        preceding_mutations: &[MagicEventKind],
    ) -> Option<Vec<MagicEventKind>> {
        let amount = super::life::amount(self, player, subject, count, choices)?;
        // A payment of 0 life changes nothing (rule 119.4b).
        if amount == 0 {
            return Some(Vec::new());
        }
        let amount = u32::try_from(amount).ok()?;
        if !self.can_pay_subject_life(player, u64::from(amount), subject) {
            return None;
        }
        life_payment_mutation(
            self.player(player)?.life,
            self.state.active_game_id(),
            player,
            preceding_mutations,
            amount,
        )
        .map(|payment| vec![payment])
    }

    pub(super) fn plan_exert_source_cost(
        &self,
        subject: super::super::in_flight::InFlightSubject,
        player: PlayerId,
        mutations: &mut Vec<MagicEventKind>,
    ) -> Option<()> {
        let super::super::in_flight::InFlightSubject::ActivatedAbility(activation) = subject else {
            return None;
        };
        super::super::exert::plan(self.rules_query(), activation.source, player, mutations).ok()
    }

    fn plan_return_permanents_cost(
        &self,
        player: PlayerId,
        subject: super::super::in_flight::InFlightSubject,
        choices: &StackChoices,
        printed_objects: &[ObjectReference],
        cost: &AdditionalCostDefinition,
        preceding_zone_changes: usize,
    ) -> Option<Vec<(ZoneChangeRequest, LastKnownId)>> {
        vizier_engine::object_cost::execute(
            &mut ReturnRules {
                engine: self,
                player,
                subject,
                choices,
                cost,
                preceding_zone_changes,
                paid_count: 0,
            },
            printed_objects,
        )
        .ok()
    }

    fn plan_exile_permanent_cost(
        &self,
        player: PlayerId,
        subject: super::super::in_flight::InFlightSubject,
        choices: &StackChoices,
        printed_objects: &[ObjectReference],
        cost: &AdditionalCostDefinition,
        preceding_zone_changes: usize,
    ) -> Option<(ZoneChangeRequest, LastKnownId)> {
        let [ObjectReference::Live(object)] = printed_objects else {
            return None;
        };
        self.additional_cost_object_matches(player, subject, cost, *object, choices)
            .then_some(())?;
        let lki_index = self
            .state
            .last_known
            .len()
            .checked_add(preceding_zone_changes)?;
        Some((
            self.additional_cost_exile_move(*object),
            LastKnownId::from_index(u32::try_from(lki_index).ok()?),
        ))
    }

    fn plan_colored_discard_cost(
        &self,
        player: PlayerId,
        printed_objects: &[ObjectReference],
        color: vizier_content_magic::ManaColor,
        nonmatching: bool,
        preceding_zone_changes: usize,
    ) -> Option<(ZoneChangeRequest, LastKnownId)> {
        let [ObjectReference::Live(object)] = printed_objects else {
            return None;
        };
        self.colored_discard_cost_object_matches(player, color, nonmatching, *object)
            .then_some(())?;
        let owner = self.owner(*object)?;
        let lki_index = self
            .state
            .last_known
            .len()
            .checked_add(preceding_zone_changes)?;
        Some((
            self.additional_cost_move(*object, owner)
                .with_reason(ZoneMoveReason::Discard(DiscardCause::Cost)),
            LastKnownId::from_index(u32::try_from(lki_index).ok()?),
        ))
    }
}

struct ReturnRules<'a> {
    engine: &'a MagicEngine,
    player: PlayerId,
    subject: super::super::in_flight::InFlightSubject,
    choices: &'a StackChoices,
    cost: &'a AdditionalCostDefinition,
    preceding_zone_changes: usize,
    paid_count: usize,
}
impl vizier_engine::object_cost::ObjectCostRules for ReturnRules<'_> {
    type Choice = ObjectReference;
    type Object = vizier_core::ObjectId;
    type Paid = (ZoneChangeRequest, LastKnownId);
    type Error = ();
    fn resolve(&self, choice: &ObjectReference) -> Result<vizier_core::ObjectId, ()> {
        match choice {
            ObjectReference::Live(object) => Ok(*object),
            ObjectReference::LastKnown(_) => Err(()),
        }
    }
    fn repeated(&self) {}
    fn eligible(&self, object: &vizier_core::ObjectId) -> Result<(), ()> {
        self.engine
            .additional_cost_object_matches(
                self.player,
                self.subject,
                self.cost,
                *object,
                self.choices,
            )
            .then_some(())
            .ok_or(())
    }
    fn pay(&mut self, object: &vizier_core::ObjectId) -> Result<Self::Paid, ()> {
        let owner = self.engine.owner(*object).ok_or(())?;
        let lki_index = self
            .engine
            .state
            .last_known
            .len()
            .checked_add(self.preceding_zone_changes)
            .ok_or(())?
            .checked_add(self.paid_count)
            .ok_or(())?;
        let paid = (
            self.engine.additional_cost_return_move(*object, owner),
            LastKnownId::from_index(u32::try_from(lki_index).map_err(|_| ())?),
        );
        self.paid_count += 1;
        Ok(paid)
    }
}
