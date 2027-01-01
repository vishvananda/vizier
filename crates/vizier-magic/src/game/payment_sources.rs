//! Shared selected-source execution with Magic-owned production effects.
use super::super::mana::{ManaSpendPermissions, UnlimitedMana};
use super::super::{
    CommandRejection, MagicEngine, ManaAbilityActivation, PaymentTriggeredMana,
    in_flight::InFlightSubject,
};
use super::{ManaSourcePaymentPlan, convoke, delve, improvise, nested_sacrifice};
use crate::state::{LastKnownId, MagicEventKind, ManaUnit, ObjectReference, ObjectRole};
use std::collections::{BTreeMap, BTreeSet};
use vizier_core::{ObjectId, PlayerId};
use vizier_engine::payment_sources::{SourceRules, execute};

#[path = "payment_source_count_prefix.rs"]
mod count_prefix;
pub(in crate::game) use count_prefix::needs_count;

struct Rules<'a, 'b> {
    engine: &'a MagicEngine,
    player: PlayerId,
    available: &'a [ManaAbilityActivation],
    rewards: Option<&'a PaymentTriggeredMana>,
    permissions: ManaSpendPermissions,
    unlimited: UnlimitedMana,
    life: vizier_core::CheckedI64,
    plan: Option<ManaSourcePaymentPlan>,
    activated: Option<Vec<ManaAbilityActivation>>,
    departed: Option<BTreeSet<ObjectId>>,
    count_prefix: Option<count_prefix::Prefix<'b>>,
    record_order: bool,
    /// The abilities that the payment names more than once.
    named_twice: BTreeSet<delve::SourceKey>,
    /// The uses so far of abilities that one payment can use again.
    repeats: std::cell::Cell<u32>,
}

fn named_twice(selected: &[ManaAbilityActivation]) -> BTreeSet<delve::SourceKey> {
    let mut seen = BTreeSet::new();
    selected
        .iter()
        .map(|activation| delve::source_key(*activation))
        .filter(|key| !seen.insert(*key))
        .collect()
}

#[derive(Default)]
struct SourcePlanOptions<'a> {
    prepare: bool,
    dependent_delve: bool,
    scratch: Option<&'a mut crate::state::MagicState>,
    persist_ordered: bool,
    forecast_capture: Option<Box<crate::state::LastKnownState>>,
}

impl<'a, 'b> Rules<'a, 'b> {
    fn new(
        engine: &'a MagicEngine,
        player: PlayerId,
        available: &'a [ManaAbilityActivation],
        selected: &[ManaAbilityActivation],
        rewards: Option<&'a PaymentTriggeredMana>,
        options: SourcePlanOptions<'b>,
    ) -> Result<Self, CommandRejection> {
        let life = engine
            .player(player)
            .ok_or(CommandRejection::UnknownPlayer)?
            .life;
        let mut count_prefix = options.scratch.map(count_prefix::Prefix::new);
        let record_order = options.persist_ordered
            || options.prepare && count_prefix.is_some() && selected.len() > 1;
        let mut plan =
            (options.prepare || count_prefix.is_some()).then(ManaSourcePaymentPlan::default);
        if let Some(capture) = options.forecast_capture {
            let plan = plan.as_mut().expect("production plan requested");
            plan.forecast_source = Some(capture.id);
            plan.mutations
                .push(MagicEventKind::ObjectInformationCaptured(capture));
            if let Some(prefix) = &mut count_prefix {
                prefix.advance(
                    engine,
                    super::super::command::BoundaryPlan {
                        before: plan.mutations.clone(),
                        ..Default::default()
                    },
                    None,
                )?;
            }
        }
        Ok(Self {
            engine,
            player,
            available,
            rewards,
            unlimited: engine.unlimited_mana_for(player),
            permissions: engine.mana_spend_permissions(player),
            plan,
            activated: options.dependent_delve.then(Vec::new),
            departed: selected
                .iter()
                .any(|activation| activation.sacrifice.is_some())
                .then(BTreeSet::new),
            life,
            count_prefix,
            record_order,
            named_twice: named_twice(selected),
            repeats: std::cell::Cell::new(0),
        })
    }
    fn mana_units(
        &self,
        activation: ManaAbilityActivation,
    ) -> Result<Vec<ManaUnit>, CommandRejection> {
        let accepted = self
            .rewards
            .and_then(|rewards| rewards.get(&activation.source));
        if let Some(accepted) = accepted {
            if !self
                .engine
                .mana_trigger_elections_valid(self.player, activation, accepted)
                .map_err(|_| CommandRejection::ManaSourceUnavailable)?
            {
                return Err(CommandRejection::ManaSourceUnavailable);
            }
            return self
                .engine
                .checked_mana_units_with_triggered_mana_choices(
                    self.player,
                    activation,
                    Some(accepted),
                )
                .map_err(|_| CommandRejection::ManaSourceUnavailable);
        }
        self.engine
            .mana_units_for(self.player, activation)
            .ok_or(CommandRejection::NotManaLand)
    }

    fn produce_effects(
        &mut self,
        activation: &ManaAbilityActivation,
    ) -> Result<Vec<ManaUnit>, CommandRejection> {
        if delve::is_delve(*activation) {
            return Ok(vec![delve::unit(*activation)]);
        }
        if let Some(activated) = &mut self.activated {
            activated.push(*activation);
        }
        if let Some(departed) = &mut self.departed {
            departed.extend(activation.sacrifice);
            if self
                .engine
                .mana_activation_disposes_object(*activation, activation.source)
            {
                departed.insert(activation.source);
            }
        }
        let life_cost = self.engine.mana_source_life_cost(*activation);
        if life_cost != 0 {
            let event = super::super::additional_cost::life_payment_mutation(
                self.life,
                self.engine.state.active_game_id(),
                self.player,
                &[],
                life_cost,
            )
            .ok_or(CommandRejection::CannotPay)?;
            let MagicEventKind::LifeChanged { after, .. } = &event else {
                unreachable!("a life cost changes the paying player's life");
            };
            self.life = *after;
            if let Some(plan) = &mut self.plan {
                plan.mutations.push(event);
            }
        }
        if self.plan.is_none() {
            return self.mana_units(*activation);
        }
        let mut produced = self.mana_units(*activation)?;
        let plan = self.plan.as_mut().expect("production plan requested");
        if convoke::is_tapping(*activation) {
            let ObjectRole::Permanent(before) = &self
                .engine
                .state
                .objects()
                .get(activation.source)
                .expect("available convoke source")
                .role
            else {
                return Err(CommandRejection::ManaSourceUnavailable);
            };
            let mut after = before.clone();
            after.set_tapped(true, self.engine.state.next_timestamp);
            plan.mutations.push(MagicEventKind::PermanentChanged {
                object: activation.source,
                before: before.clone(),
                after,
                tapped_by: Some(self.player),
            });
            return Ok(vec![convoke::unit(*activation)]);
        }
        let definition = self
            .engine
            .effective_mana_ability_definition(activation.source, activation.ability_ordinal)
            .ok_or(CommandRejection::NotManaLand)?;
        let ability = definition
            .activation
            .as_ref()
            .ok_or(CommandRejection::NotManaLand)?;
        self.engine.append_activation_tracking(
            self.player,
            crate::AbilityActivation {
                source: activation.source,
                ability_ordinal: activation.ability_ordinal,
            },
            definition,
            &mut plan.mutations,
        );
        self.engine
            .append_mana_followups(self.player, *activation, None, &mut plan.mutations)
            .map_err(|_| CommandRejection::ManaSourceUnavailable)?;
        if let Some(cost) = ability.source_counter_cost {
            super::super::source_counter::pay_cost(
                self.engine,
                activation.source,
                cost,
                &mut plan.mutations,
            )
            .map_err(|_| CommandRejection::CannotPay)?;
        }
        if let Some((counter, _)) = definition.activation_time_source_counter_payment() {
            let amount = super::counter_mana::mana_counters_removed(*activation)
                .ok_or(CommandRejection::CannotPay)?;
            super::super::source_counter::pay_amount(
                self.engine,
                activation.source,
                counter,
                i64::from(amount),
                &mut plan.mutations,
            )
            .map_err(|_| CommandRejection::CannotPay)?;
        }
        self.engine
            .plan_activation_source_symbol(activation.source, ability, Some(self.player), plan)
            .map_err(|_| CommandRejection::CannotPay)?;
        self.engine
            .apply_mana_ability_counter_changes(self.player, *activation, None, &mut plan.mutations)
            .map_err(|_| CommandRejection::ManaSourceUnavailable)?;
        let disposition = self
            .engine
            .mana_source_disposition(self.player, *activation, ability.source_disposition)
            .map_err(|_| CommandRejection::ManaSourceUnavailable)?;
        if disposition.leaves_battlefield() {
            let request = self
                .engine
                .activation_source_disposition_request(activation.source, disposition)
                .ok()
                .flatten()
                .ok_or(CommandRejection::ManaSourceUnavailable)?;
            let requests = vec![request];
            let last_known = self
                .engine
                .state
                .last_known
                .len()
                .checked_add(
                    plan.zone_change_batches.len() + usize::from(plan.forecast_source.is_some()),
                )
                .and_then(|index| u32::try_from(index).ok())
                .map(LastKnownId::from_index)
                .ok_or(CommandRejection::ManaSourceUnavailable)?;
            for unit in &mut produced {
                if unit.source == ObjectReference::Live(activation.source) {
                    unit.source = ObjectReference::LastKnown(last_known);
                }
            }
            plan.zone_change_batches.push(requests);
        }
        if let Some(victim) = activation.sacrifice {
            let (request, last_known) = nested_sacrifice::plan(
                self.engine,
                self.player,
                *activation,
                plan.preceding_zone_changes_and_captures(),
            )
            .ok_or(CommandRejection::CannotPay)?;
            for unit in &mut produced {
                if unit.source == ObjectReference::Live(victim) {
                    unit.source = ObjectReference::LastKnown(last_known);
                }
            }
            plan.zone_change_batches.push(vec![request]);
        }
        Ok(produced)
    }
}
impl SourceRules for Rules<'_, '_> {
    type Source = (delve::SourceKey, u32);
    type Selection = ManaAbilityActivation;
    type Unit = ManaUnit;
    type Error = CommandRejection;
    fn source(&self, activation: &ManaAbilityActivation) -> Self::Source {
        // Each use of a repeatable ability is a source of its own. Only an
        // ability that the payment names twice needs the look up.
        let use_number = if self.named_twice.contains(&delve::source_key(*activation))
            && self.engine.mana_source_repeats(*activation)
        {
            self.repeats.set(self.repeats.get().saturating_add(1));
            self.repeats.get()
        } else {
            0
        };
        (delve::source_key(*activation), use_number)
    }
    fn duplicate(&self) -> CommandRejection {
        CommandRejection::ManaSourceUnavailable
    }
    fn validate(&self, activation: &ManaAbilityActivation) -> Result<(), CommandRejection> {
        if self
            .count_prefix
            .as_ref()
            .is_some_and(|prefix| !prefix.allows(self.engine, self.player, *activation))
        {
            return Err(CommandRejection::ManaSourceUnavailable);
        }
        if !delve::is_delve(*activation)
            && self.departed.as_ref().is_some_and(|departed| {
                departed.contains(&activation.source)
                    || activation
                        .sacrifice
                        .is_some_and(|object| departed.contains(&object))
            })
        {
            return Err(CommandRejection::ManaSourceUnavailable);
        }
        let offered = self.available.iter().any(|offer| {
            self.engine
                .mana_source_selection_matches(*offer, *activation)
        });
        let dependent = delve::is_delve(*activation)
            && self.activated.as_ref().is_some_and(|sources| {
                sources.iter().any(|paid| {
                    paid.source == activation.source
                        && delve::from_mana_sacrifice(self.engine, self.player, *paid)
                            == Some(*activation)
                })
            });
        (offered || dependent)
            .then_some(())
            .ok_or(CommandRejection::ManaSourceUnavailable)
    }
    fn pay_activation(
        &self,
        activation: &ManaAbilityActivation,
        pool: &[ManaUnit],
    ) -> Result<Vec<ManaUnit>, CommandRejection> {
        let requirements = self
            .engine
            .mana_activation_requirements(*activation)
            .ok_or(CommandRejection::ManaSourceUnavailable)?;
        if requirements.is_empty() {
            return Ok(pool.to_vec());
        }
        super::super::mana::spend_mana(
            pool,
            &requirements,
            &self
                .engine
                .mana_spend_kind_for_activation_source(activation.source),
            &self.permissions,
            self.unlimited,
        )
        .map(|payment| payment.remaining)
        .ok_or(CommandRejection::CannotPay)
    }
    fn produce(
        &mut self,
        activation: &ManaAbilityActivation,
    ) -> Result<Vec<ManaUnit>, CommandRejection> {
        let start = self
            .plan
            .as_ref()
            .map(|plan| (plan.mutations.len(), plan.zone_change_batches.len()));
        let units = self.produce_effects(activation)?;
        if let (Some(prefix), Some(plan), Some((events, zones))) =
            (&mut self.count_prefix, &mut self.plan, start)
        {
            prefix.advance(
                self.engine,
                super::super::command::BoundaryPlan {
                    before: plan.mutations[events..].to_vec(),
                    zone_change_batches: plan.zone_change_batches[zones..].to_vec(),
                    ..Default::default()
                },
                self.record_order.then_some(&mut plan.ordered_departures),
            )?;
            if self.record_order {
                plan.ordered_source_ends
                    .push((plan.mutations.len(), plan.zone_change_batches.len()));
            }
        }
        Ok(units)
    }
}

pub(super) fn preview(
    engine: &MagicEngine,
    player: PlayerId,
    available: &[ManaAbilityActivation],
    sources: &[ManaAbilityActivation],
    rewards: Option<&PaymentTriggeredMana>,
    pool: &mut Vec<ManaUnit>,
    dependent_delve: bool,
) -> Result<(), CommandRejection> {
    let mut scratch = payment_scratch(engine, sources);
    let ordered = improvise::ordered_sources(sources)
        .copied()
        .collect::<Vec<_>>();
    execute(
        &mut Rules::new(
            engine,
            player,
            available,
            sources,
            rewards,
            SourcePlanOptions {
                prepare: false,
                dependent_delve,
                scratch: scratch.as_mut(),
                ..Default::default()
            },
        )?,
        &ordered,
        pool,
    )
}
pub(super) fn prepare(
    engine: &MagicEngine,
    player: PlayerId,
    available: &[ManaAbilityActivation],
    sources: &[ManaAbilityActivation],
    rewards: Option<&PaymentTriggeredMana>,
    pool: &mut Vec<ManaUnit>,
    subject: Option<InFlightSubject>,
) -> Result<ManaSourcePaymentPlan, CommandRejection> {
    let forecast_capture = subject
        .map(|subject| super::super::forecast::capture_payment_source(engine, subject))
        .transpose()
        .map_err(|_| CommandRejection::ManaSourceUnavailable)?
        .flatten();
    if sources.is_empty() && forecast_capture.is_none() {
        engine
            .player(player)
            .ok_or(CommandRejection::UnknownPlayer)?;
        return Ok(ManaSourcePaymentPlan::default());
    }
    let mut scratch = payment_scratch(engine, sources);
    prepare_sources(
        engine,
        player,
        available,
        sources,
        rewards,
        pool,
        SourcePlanOptions {
            prepare: true,
            dependent_delve: subject.is_some_and(|subject| delve::applies(engine, player, subject)),
            scratch: scratch.as_mut(),
            forecast_capture,
            ..Default::default()
        },
    )
}

/// Stage one Assist window on the same query engine that will price the next
/// window. Only the typed source mutations are applied; both mana pools stay
/// outstanding until the principal and contributor pay their locked shares.
pub(super) fn stage_assist_window(
    engine: &mut MagicEngine,
    player: PlayerId,
    sources: &[ManaAbilityActivation],
    rewards: &PaymentTriggeredMana,
    pool: &mut Vec<ManaUnit>,
) -> Result<ManaSourcePaymentPlan, CommandRejection> {
    if sources.is_empty() {
        return Ok(ManaSourcePaymentPlan::default());
    }
    let available = engine.potential_counted_mana_abilities(player, false);
    let mut scratch = engine.state.clone();
    let plan = prepare_sources(
        engine,
        player,
        &available,
        sources,
        Some(rewards),
        pool,
        SourcePlanOptions {
            prepare: true,
            scratch: Some(&mut scratch),
            persist_ordered: true,
            ..Default::default()
        },
    )?;
    engine.state = scratch;
    Ok(plan)
}

fn prepare_sources(
    engine: &MagicEngine,
    player: PlayerId,
    available: &[ManaAbilityActivation],
    sources: &[ManaAbilityActivation],
    rewards: Option<&PaymentTriggeredMana>,
    pool: &mut Vec<ManaUnit>,
    options: SourcePlanOptions<'_>,
) -> Result<ManaSourcePaymentPlan, CommandRejection> {
    let persist = options.persist_ordered;
    let mut rules = Rules::new(engine, player, available, sources, rewards, options)?;
    let ordered = improvise::ordered_sources(sources)
        .copied()
        .collect::<Vec<_>>();
    execute(&mut rules, &ordered, pool)?;
    if persist {
        rules
            .count_prefix
            .take()
            .expect("ordered scratch prefix")
            .persist();
    }
    let mut plan = rules.plan.expect("production plan requested");
    plan.delve.extend(
        sources
            .iter()
            .filter(|source| delve::is_delve(**source))
            .map(|source| source.source),
    );
    plan.mana_activations = sources
        .iter()
        .copied()
        .filter(|activation| !convoke::is_tapping(*activation) && !delve::is_delve(*activation))
        .map(
            |activation| super::super::command::ManaActivationObservation {
                address: engine.state.active_flow_address(),
                player,
                activation,
            },
        )
        .collect();
    Ok(plan)
}

fn payment_scratch(
    engine: &MagicEngine,
    sources: &[ManaAbilityActivation],
) -> Option<crate::state::MagicState> {
    (engine.pack.has_counted_mana_conditions()
        && sources
            .iter()
            .copied()
            .any(|source| count_prefix::needs_count(engine, source)))
    .then(|| engine.state.clone())
}

/// A counted payment quote shares one scratch state across all candidate orders.
/// Each query rolls back its journal before the next candidate is considered.
pub(in crate::game) struct CountedPlanProbe<'a> {
    engine: &'a MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    scratch: crate::state::MagicState,
    available: Vec<ManaAbilityActivation>,
}

impl<'a> CountedPlanProbe<'a> {
    pub(in crate::game) fn for_offers(
        engine: &'a MagicEngine,
        player: PlayerId,
        subject: InFlightSubject,
        available: &[ManaAbilityActivation],
    ) -> Option<Self> {
        let scratch = payment_scratch(engine, available)?;
        Some(Self {
            engine,
            player,
            subject,
            scratch,
            available: engine.payment_mana_candidates(player, subject, true),
        })
    }

    pub(in crate::game) fn admits(&mut self, choices: &[ManaAbilityActivation]) -> bool {
        !choices
            .iter()
            .copied()
            .any(|source| count_prefix::needs_count(self.engine, source))
            || self.stage(choices).is_ok()
    }

    pub(in crate::game) fn admits_with_rewards(
        &mut self,
        choices: &[ManaAbilityActivation],
        rewards: &PaymentTriggeredMana,
    ) -> bool {
        self.stage_with_rewards(choices, Some(rewards)).is_ok()
    }

    pub(super) fn retain_offers(
        &mut self,
        choices: &[ManaAbilityActivation],
        offers: &mut Vec<ManaAbilityActivation>,
    ) -> Result<(), CommandRejection> {
        let rules = self.stage(choices)?;
        let prefix = rules
            .count_prefix
            .as_ref()
            .expect("counted query uses a scratch state");
        let mut by_source = BTreeMap::new();
        offers.retain(|offer| {
            *by_source
                .entry((offer.source, offer.ability_ordinal))
                .or_insert_with(|| prefix.allows(rules.engine, rules.player, *offer))
        });
        Ok(())
    }

    fn stage(
        &mut self,
        choices: &[ManaAbilityActivation],
    ) -> Result<Rules<'_, '_>, CommandRejection> {
        self.stage_with_rewards(choices, None)
    }

    fn stage_with_rewards<'s>(
        &'s mut self,
        choices: &[ManaAbilityActivation],
        rewards: Option<&'s PaymentTriggeredMana>,
    ) -> Result<Rules<'s, 's>, CommandRejection> {
        let mut pool = self
            .engine
            .player(self.player)
            .ok_or(CommandRejection::UnknownPlayer)?
            .mana
            .clone();
        let rewards = rewards.or_else(|| {
            self.engine
                .in_flight
                .as_ref()
                .filter(|cursor| {
                    cursor.subject == self.subject && cursor.decision_player == self.player
                })
                .map(|cursor| &cursor.source_mana_rewards)
        });
        let mut rules = Rules::new(
            self.engine,
            self.player,
            &self.available,
            choices,
            rewards,
            SourcePlanOptions {
                prepare: false,
                dependent_delve: delve::applies(self.engine, self.player, self.subject),
                scratch: Some(&mut self.scratch),
                ..Default::default()
            },
        )?;
        let ordered = improvise::ordered_sources(choices)
            .copied()
            .collect::<Vec<_>>();
        execute(&mut rules, &ordered, &mut pool)?;
        Ok(rules)
    }
}
