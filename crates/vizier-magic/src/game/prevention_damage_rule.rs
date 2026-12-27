//! The static damage rules (rules 614.1a, 615.1 and 616.1). One rule makes one
//! candidate for each player or object whose damage it changes, so that each
//! of them orders the effects on their own damage. A candidate applies to each
//! source and recipient pair of that damage by itself (rule 120.4).
//!
//! The source test, the object test, the player test, the damage kind and the
//! prevention shield are those of the effects that a resolution creates.
//!
//! For one damage event the work of one rule is one source test for each
//! assignment and one recipient test for each recipient. Nothing scans the
//! battlefield.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::{BTreeMap, BTreeSet};

use vizier_content_magic::{DamageRuleInput, StaticDamageRule};
use vizier_core::{CheckedI64, ObjectId, PlayerId};
use vizier_engine::prevention::Shield;
use vizier_rules::{
    DamageAmountChange, DamageChange, DamageCounterCount, DamageCounters, DamageMatch, DamageParty,
    DamageSourceKind, ProtectedPlayers,
};

use super::described::{Selection, protects};
use super::matching::{recipient_amount, set_recipient_amount};
use super::{
    CounterChanges, DamageAffected, DamageInterceptionKind, EngineFault, PreventionCandidate,
};
use crate::game::damage_interception_policy::{forbids_creature_interception, is_creature};
use crate::game::evaluator::PredicateInput;
use crate::game::event_body;
use crate::game::query::RulesQuery;
use crate::game::source_counter::{kind_id_from_runtime_tag, object_counter_change};
use crate::state::{
    DAMAGE_PREVENTION_REPLACEMENT_CLASS, DamageEvent, DamageInterception, DamagePrevention,
    DamagePreventionProgress, DamageRecipient, DamageSourceAssignment, GameInt, MagicEventKind,
    ObjectReference, ObjectRole, RulesSource, TextWordSubstitution, TypedValue,
};

/// A rule with what it reads from its source.
struct Bound<'r> {
    rule: &'r StaticDamageRule,
    reference: ObjectReference,
    source: ObjectId,
    controller: PlayerId,
    host: Option<ObjectId>,
    /// The change of the rule, with what it reads from the source. `None`
    /// changes nothing.
    change: Option<DamageChange>,
    substitutions: Vec<TextWordSubstitution>,
}

impl<'r> Bound<'r> {
    fn new(
        query: RulesQuery<'_>,
        source: ObjectId,
        rule: &'r StaticDamageRule,
    ) -> Result<Self, EngineFault> {
        let reference = ObjectReference::Live(source);
        Ok(Self {
            rule,
            source,
            controller: query
                .controller(source)
                .ok_or(EngineFault::Characteristics)?,
            host: query.attached_object(source),
            change: bound_change(query, source, rule.change)?,
            substitutions: crate::game::text_words::substitutions(query, &reference),
            reference,
        })
    }

    fn holds(
        &self,
        query: &RulesQuery<'_>,
        party: &DamageParty<DamageRuleInput>,
        object: &ObjectReference,
    ) -> Result<bool, EngineFault> {
        match party {
            DamageParty::Any => Ok(true),
            // Only the recipients are named this way, beside their players.
            DamageParty::OfThosePlayers => Ok(false),
            DamageParty::Host => Ok(self
                .host
                .is_some_and(|host| *object == ObjectReference::Live(host))),
            DamageParty::Described { predicate, inputs } => Selection {
                predicate,
                inputs: inputs
                    .iter()
                    .map(|input| match input {
                        DamageRuleInput::Controller => PredicateInput::Player(self.controller),
                        DamageRuleInput::Source => PredicateInput::Object(&self.reference),
                        DamageRuleInput::Subtype(name) => PredicateInput::SubtypeName(name),
                    })
                    .collect(),
            }
            .describes(query, object, &self.substitutions),
        }
    }

    /// Whether the rule names this player among its recipients.
    fn names(&self, query: &RulesQuery<'_>, players: ProtectedPlayers, player: PlayerId) -> bool {
        match players {
            ProtectedPlayers::Chosen => query.chosen_player(self.source) == Some(player),
            ProtectedPlayers::Enchanted => query.attached_player(self.source) == Some(player),
            ProtectedPlayers::None
            | ProtectedPlayers::Controller
            | ProtectedPlayers::Each
            | ProtectedPlayers::Opponents => protects(query, players, self.controller, player),
        }
    }

    /// The events whose kind and source describe this assignment. The source
    /// is read as it would deal the damage, or from its last known
    /// information (rules 609.7b and 615.9).
    fn events(
        &self,
        query: &RulesQuery<'_>,
        assignment: &DamageSourceAssignment,
    ) -> Result<Vec<&'r DamageMatch<DamageRuleInput>>, EngineFault> {
        let mut events = Vec::new();
        for event in &self.rule.events {
            if !event.damage.covers(assignment.combat) {
                continue;
            }
            let (source, role) = query.damage_source_reference(&assignment.source)?;
            let kind = match event.source_kind {
                DamageSourceKind::Any => true,
                DamageSourceKind::Permanent => matches!(role, ObjectRole::Permanent(_)),
                DamageSourceKind::Spell => matches!(role, ObjectRole::Spell(_)),
            };
            if kind && self.holds(query, &event.source, &source)? {
                events.push(event);
            }
        }
        Ok(events)
    }

    /// Whether one of these events names the recipient of positive damage.
    /// Damage of zero is not dealt, so nothing changes it (rule 614.7).
    fn changes(
        &self,
        query: &RulesQuery<'_>,
        events: &[&DamageMatch<DamageRuleInput>],
        recipient: &DamageRecipient,
    ) -> Result<bool, EngineFault> {
        let amount = recipient_amount(recipient);
        let Some(change) = self.change else {
            return Ok(false);
        };
        if self.rule.change == DamageChange::RaiseToSourcePower
            && !matches!(change, DamageChange::Set(power) if amount.get() < i64::from(power))
        {
            return Ok(false);
        }
        if amount <= CheckedI64::ZERO
            || !self
                .rule
                .threshold
                .is_none_or(|threshold| threshold.admits(amount.get()))
        {
            return Ok(false);
        }
        for event in events {
            let named = match recipient {
                DamageRecipient::Player { player, .. } => self.names(query, event.players, *player),
                DamageRecipient::Object { object, .. } => match &event.objects {
                    Some(DamageParty::OfThosePlayers) => query
                        .controller(*object)
                        .is_some_and(|player| self.names(query, event.players, player)),
                    Some(objects) => self.holds(query, objects, &ObjectReference::Live(*object))?,
                    None => false,
                },
            };
            if named {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// The change of a rule with the number that it reads from its source. A
/// number that is not positive changes nothing.
fn bound_change(
    query: RulesQuery<'_>,
    source: ObjectId,
    change: DamageChange,
) -> Result<Option<DamageChange>, EngineFault> {
    let counters = |kind: u32| -> Result<Option<u32>, EngineFault> {
        let kind =
            kind_id_from_runtime_tag(i64::from(kind)).ok_or(EngineFault::ProgramEvaluation)?;
        let count = query
            .object(source)
            .ok_or(EngineFault::Characteristics)?
            .counters
            .get(&kind)
            .map_or(0, |count| count.get());
        Ok(u32::try_from(count).ok().filter(|count| *count > 0))
    };
    let power = || -> Result<Option<u32>, EngineFault> {
        Ok(query
            .characteristic_query(false)
            .derive_shared(source)
            .map_err(|_| EngineFault::Characteristics)?
            .power
            .and_then(|power| u32::try_from(power.get()).ok())
            .filter(|power| *power > 0))
    };
    Ok(match change {
        DamageChange::RaiseToSourcePower => power()?.map(DamageChange::Set),
        DamageChange::AddSourcePower => power()?.map(DamageChange::Add),
        DamageChange::AddSourceCounters(kind) => counters(kind)?.map(DamageChange::Add),
        DamageChange::PreventAll
        | DamageChange::Prevent(_)
        | DamageChange::PreventAllBut(_)
        | DamageChange::PreventHalfRoundedUp
        | DamageChange::PreventHalfRoundedDown
        | DamageChange::Multiply(_)
        | DamageChange::Add(_)
        | DamageChange::Subtract(_)
        | DamageChange::HalveRoundedUp
        | DamageChange::HalveRoundedDown
        | DamageChange::Cancel
        | DamageChange::Set(_)
        | DamageChange::PreventAllForBody
        | DamageChange::PreventAllForBodyOfDamage
        | DamageChange::CancelForBody => Some(change),
    })
}

fn affected_by(recipient: &DamageRecipient) -> DamageAffected {
    match recipient {
        DamageRecipient::Player { player, .. } => DamageAffected::Player(*player),
        DamageRecipient::Object { object, .. } => DamageAffected::Object(*object),
    }
}

/// The rule of one static ability, as a candidate for each affected player or
/// object that it has not yet applied to (rule 614.5).
pub(super) fn candidates(
    query: RulesQuery<'_>,
    candidates: &mut Vec<PreventionCandidate>,
    // All the damage, and the damage that can be prevented.
    (original, preventable): (&DamageEvent, &DamageEvent),
    consumed: &BTreeSet<DamageInterception>,
    (source, program): (ObjectId, vizier_content_magic::ProgramId),
    rule: &StaticDamageRule,
) -> Result<(), EngineFault> {
    let prevents = rule.change.prevents();
    // A rule that changes counters takes place also for damage that it
    // can't prevent (rule 615.12).
    let filtered = prevents && !rule.acts_beside_amount();
    let damage = if filtered { preventable } else { original };
    let bound = Bound::new(query, source, rule)?;
    let mut changed = BTreeSet::new();
    for assignment in &damage.assignments {
        let events = bound.events(&query, assignment)?;
        if events.is_empty()
            || filtered
                && crate::game::damage_prevention_prohibition::holds_for(
                    &query,
                    &assignment.source,
                    assignment.combat,
                )
        {
            continue;
        }
        for recipient in &assignment.recipients {
            if bound.changes(&query, &events, recipient)? {
                changed.insert(affected_by(recipient));
            }
        }
    }
    for affected in changed {
        let interception = DamageInterception::StaticAbilityForAffected {
            source,
            program,
            affected,
        };
        if consumed.contains(&interception)
            || filtered && query.damage_interception_restricted(affected)
        {
            continue;
        }
        candidates.push(PreventionCandidate {
            interception,
            affected,
            priority: DAMAGE_PREVENTION_REPLACEMENT_CLASS,
            kind: if prevents {
                DamageInterceptionKind::Prevention
            } else {
                DamageInterceptionKind::Replacement
            },
            source: Some(source),
        });
    }
    Ok(())
}

/// Keep the damage that a rule with a body in its place has taken from the
/// affected player or object, for that body (rule 614.1a).
///
/// The work is linear in the damage.
pub(super) fn note_replaced(
    query: &RulesQuery<'_>,
    progress: &mut DamagePreventionProgress,
    before: &DamageEvent,
    interception: DamageInterception,
) -> Result<(), EngineFault> {
    let DamageInterception::StaticAbilityForAffected {
        source,
        program,
        affected,
    } = interception
    else {
        return Ok(());
    };
    if query.live_damage_rule(source, program)?.change != DamageChange::CancelForBody {
        return Ok(());
    }
    let total = |damage: &DamageEvent| {
        totals(damage)
            .into_iter()
            .filter(|((_, to), _)| *to == affected)
            .fold(0_i64, |sum, (_, amount)| sum.saturating_add(amount))
    };
    let taken = total(before).saturating_sub(total(&progress.damage));
    if taken > 0 {
        progress
            .replaced
            .insert(interception, CheckedI64::new(taken));
    }
    Ok(())
}

/// Queue the records of the bodies that follow this prevention, of static
/// rules and of created effects.
pub(super) fn record_bodies(
    query: RulesQuery<'_>,
    progress: &DamagePreventionProgress,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    record_effect_bodies(query, progress, mutations)?;
    record_rule_bodies(query, progress, mutations)
}

/// The body of each created effect that prevented damage (rule 615.5). It
/// takes the prevented amount and the one source that its effect names.
///
/// The work is linear in the receipts.
fn record_effect_bodies(
    query: RulesQuery<'_>,
    progress: &DamagePreventionProgress,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let mut prevented = BTreeMap::new();
    for result in progress
        .damage
        .prevention
        .iter()
        .filter_map(DamagePrevention::shield)
    {
        let total = prevented.entry(result.effect).or_insert(0_i64);
        *total = total
            .checked_add(result.prevented.get())
            .ok_or(EngineFault::ProgramEvaluation)?;
    }
    // An effect that cancels damage prevents nothing: its body runs for each
    // event that it applied to.
    for interception in &progress.consumed {
        let (DamageInterception::Effect(effect)
        | DamageInterception::EffectForObject { effect, .. }) = interception
        else {
            continue;
        };
        if query
            .effect(*effect)
            .map(|state| super::described::cancels_for_body(&query, state))
            .transpose()?
            .unwrap_or(false)
        {
            prevented.insert(*effect, 0);
        }
    }
    for (effect, amount) in prevented {
        let Some(effect) = query.effect(effect) else {
            continue;
        };
        if !super::described::has_body(effect)
            || (amount <= 0 && !super::described::cancels_for_body(&query, effect)?)
        {
            continue;
        }
        let Some(rider) = super::described::body_rider(&query, effect)? else {
            continue;
        };
        let RulesSource::Object(source) = &effect.source else {
            return Err(EngineFault::ProgramEvaluation);
        };
        let controller = effect.controller.ok_or(EngineFault::ProgramEvaluation)?;
        let body = event_body::BodyRule::created(query, rider.ability, source.clone(), controller)?;
        let mut values = vec![TypedValue::Integer(GameInt::new(amount))];
        if let Some(mut named) = rider.source {
            query
                .resume_information_reference(&mut named)
                .ok_or(EngineFault::ProgramEvaluation)?;
            values.push(TypedValue::Object(named));
        }
        // The target is the last value of the record.
        values.extend(rider.target);
        event_body::record(query, mutations, vec![body], &values)?;
    }
    Ok(())
}

/// Queue the records of the rules with an event body that applied to this
/// damage (rule 615.5). Each takes what its rule prevented, which is nothing
/// for damage that can't be prevented (rule 615.12). A body for "that many"
/// takes the damage that the rule saw, prevented or not.
///
/// The work is linear in the applied interceptions, receipts and damage.
fn record_rule_bodies(
    query: RulesQuery<'_>,
    progress: &DamagePreventionProgress,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let applied = progress
        .consumed
        .iter()
        .filter_map(|interception| match *interception {
            DamageInterception::StaticAbilityForAffected {
                source,
                program,
                affected,
            } => Some((source, program, affected)),
            DamageInterception::Effect(_)
            | DamageInterception::EffectForObject { .. }
            | DamageInterception::DeclineForObject { .. }
            | DamageInterception::CounterBacked { .. }
            | DamageInterception::ShieldCounter { .. }
            | DamageInterception::StaticAbility { .. }
            | DamageInterception::StaticAbilityForOccurrence { .. }
            | DamageInterception::EffectPart { .. } => None,
        })
        .collect::<Vec<_>>();
    if applied.is_empty() {
        return Ok(());
    }
    let mut prevented = BTreeMap::new();
    for receipt in &progress.damage.prevention {
        let DamagePrevention::Receipt(receipt) = receipt else {
            continue;
        };
        let Some(ObjectReference::Live(by)) = receipt.by else {
            continue;
        };
        let (affected, amount) = match receipt.recipient {
            DamageRecipient::Player { player, amount, .. } => {
                (DamageAffected::Player(player), amount)
            }
            DamageRecipient::Object { object, amount } => (DamageAffected::Object(object), amount),
        };
        let total = prevented.entry((by, affected)).or_insert(0_i64);
        *total = total
            .checked_add(amount.get())
            .ok_or(EngineFault::ProgramEvaluation)?;
    }
    for (source, program, affected) in applied {
        let Some(body) = event_body::rule_of(query, source, program)? else {
            continue;
        };
        let rule = query.live_damage_rule(source, program)?;
        let mut amount = prevented.get(&(source, affected)).copied().unwrap_or(0);
        if rule.change == DamageChange::PreventAllForBodyOfDamage {
            amount = amount
                .checked_add(remaining(query, &progress.damage, source, &rule, affected)?)
                .ok_or(EngineFault::ProgramEvaluation)?;
        }
        let mut values = rule_body_values(amount, affected);
        if rule.change == DamageChange::CancelForBody {
            let interception = DamageInterception::StaticAbilityForAffected {
                source,
                program,
                affected,
            };
            let Some(replaced) = progress.replaced.get(&interception) else {
                continue;
            };
            values = rule_body_values(replaced.get(), affected);
            // "That player" is the one that would have been dealt damage.
            if let DamageAffected::Player(player) = affected {
                values.push(TypedValue::Player(player));
            }
        }
        event_body::record(query, mutations, vec![body], &values)?;
    }
    Ok(())
}

/// The values of a rule's body: the amount, then the object that would have
/// received the damage.
fn rule_body_values(amount: i64, affected: DamageAffected) -> Vec<TypedValue> {
    let mut values = vec![TypedValue::Integer(GameInt::new(amount))];
    match affected {
        DamageAffected::Object(object) => {
            values.push(TypedValue::Object(ObjectReference::Live(object)));
        }
        DamageAffected::Player(_) => {}
    }
    values
}

/// The damage to one player or object that the rule names and that is still
/// there.
fn remaining(
    query: RulesQuery<'_>,
    damage: &DamageEvent,
    source: ObjectId,
    rule: &StaticDamageRule,
    affected: DamageAffected,
) -> Result<i64, EngineFault> {
    let bound = Bound::new(query, source, rule)?;
    let mut total = 0_i64;
    for assignment in &damage.assignments {
        let events = bound.events(&query, assignment)?;
        if events.is_empty() {
            continue;
        }
        for recipient in &assignment.recipients {
            if affected_by(recipient) == affected && bound.changes(&query, &events, recipient)? {
                total = total
                    .checked_add(recipient_amount(recipient).get())
                    .ok_or(EngineFault::ProgramEvaluation)?;
            }
        }
    }
    Ok(total)
}

/// Change every part of one player's or object's damage that the rule names,
/// and the counters that change with it.
pub(super) fn apply(
    query: RulesQuery<'_>,
    damage: &mut DamageEvent,
    source: ObjectId,
    rule: &StaticDamageRule,
    affected: DamageAffected,
    counter_changes: &mut CounterChanges,
) -> Result<(), EngineFault> {
    let bound = Bound::new(query, source, rule)?;
    let prevents = rule.change.prevents();
    // A rule with counters is not behind the filter of unpreventable damage,
    // so it tests here what it can't prevent.
    let restricted =
        prevents && rule.acts_beside_amount() && query.damage_interception_restricted(affected);
    let mut replaced = 0_i64;
    let mut sources = 0_u32;
    for assignment in &mut damage.assignments {
        let events = bound.events(&query, assignment)?;
        if events.is_empty() {
            continue;
        }
        let spares_creatures = prevents
            && rule.acts_beside_amount()
            && !assignment.combat
            && forbids_creature_interception(&query, &assignment.source);
        let unstoppable = prevents
            && crate::game::damage_prevention_prohibition::holds_for(
                &query,
                &assignment.source,
                assignment.combat,
            );
        let mut applied = false;
        for recipient in &mut assignment.recipients {
            if affected_by(recipient) != affected || !bound.changes(&query, &events, recipient)? {
                continue;
            }
            let amount = recipient_amount(recipient).get();
            replaced = replaced
                .checked_add(amount)
                .ok_or(EngineFault::ProgramEvaluation)?;
            applied = true;
            let change = bound
                .change
                .and_then(|change| change.of(amount))
                .ok_or(EngineFault::ProgramEvaluation)?;
            match change {
                DamageAmountChange::Prevent(count) => {
                    let unpreventable = restricted
                        || unstoppable
                        || spares_creatures
                            && match recipient {
                                DamageRecipient::Object { object, .. } => {
                                    is_creature(&query, *object)?
                                }
                                DamageRecipient::Player { .. } => false,
                            };
                    if !unpreventable {
                        Shield::new(CheckedI64::new(count))
                            .apply([recipient])
                            .map_err(|_| EngineFault::ProgramEvaluation)?;
                    }
                }
                DamageAmountChange::Replace(amount) => {
                    set_recipient_amount(recipient, CheckedI64::new(amount));
                }
            }
        }
        if applied {
            sources = sources.saturating_add(1);
        }
        assignment
            .recipients
            .retain(|recipient| recipient_amount(recipient) > CheckedI64::ZERO);
    }
    if let Some(counters) = rule.counters
        && sources > 0
    {
        plan_counters(query, counter_changes, source, counters, replaced, sources)?;
    }
    Ok(())
}

/// Add the change of the source's counters to the changes that this damage
/// event already makes.
fn plan_counters(
    query: RulesQuery<'_>,
    counter_changes: &mut CounterChanges,
    source: ObjectId,
    counters: DamageCounters,
    replaced: i64,
    sources: u32,
) -> Result<(), EngineFault> {
    let number = match counters.count {
        DamageCounterCount::Damage => replaced,
        DamageCounterCount::EachSource(count) => i64::from(count)
            .checked_mul(i64::from(sources))
            .ok_or(EngineFault::ProgramEvaluation)?,
        DamageCounterCount::Once(count) => i64::from(count),
    };
    let kind = kind_id_from_runtime_tag(counters.kind).ok_or(EngineFault::ProgramEvaluation)?;
    let current = query
        .object(source)
        .ok_or(EngineFault::Characteristics)?
        .counters
        .get(&kind)
        .copied()
        .unwrap_or(CheckedI64::ZERO);
    let planned = counter_changes
        .get(&(source, kind))
        .map(|(_, after)| *after);
    let amount = CheckedI64::new(if counters.remove { -number } else { number });
    if let Some(MagicEventKind::ObjectCounterChanged { after, .. }) =
        object_counter_change(source, kind, current, amount, planned.into_iter())?
    {
        counter_changes
            .entry((source, kind))
            .or_insert((current, after))
            .1 = after;
    }
    Ok(())
}

/// The damage of each source to each player or object.
fn totals(damage: &DamageEvent) -> BTreeMap<(&ObjectReference, DamageAffected), i64> {
    let mut totals = BTreeMap::new();
    for assignment in &damage.assignments {
        for recipient in &assignment.recipients {
            let total = totals
                .entry((&assignment.source, affected_by(recipient)))
                .or_insert(0_i64);
            *total = total.saturating_add(recipient_amount(recipient).get());
        }
    }
    totals
}

/// A redirected part is the same damage, so a rule that changed it for its
/// first recipient does not apply to it again for the next (rule 614.5).
/// `before` is the damage as it was before the redirection.
pub(super) fn follow_redirection(
    consumed: &mut BTreeSet<DamageInterception>,
    before: &DamageEvent,
    after: &DamageEvent,
) {
    // The rules that have applied, by the player or object they applied for.
    let mut applied = BTreeMap::<DamageAffected, Vec<_>>::new();
    for interception in consumed.iter() {
        if let DamageInterception::StaticAbilityForAffected {
            source,
            program,
            affected,
        } = *interception
        {
            applied.entry(affected).or_default().push((source, program));
        }
    }
    if applied.is_empty() {
        return;
    }
    let (before, after) = (totals(before), totals(after));
    // For each source of damage, the rules of the recipients that lost some.
    let mut lost = BTreeMap::<&ObjectReference, BTreeSet<_>>::new();
    for (key, total) in &before {
        if after.get(key).copied().unwrap_or(0) < *total
            && let Some(rules) = applied.get(&key.1)
        {
            lost.entry(key.0).or_default().extend(rules.iter().copied());
        }
    }
    for (key, total) in &after {
        if before.get(key).copied().unwrap_or(0) < *total
            && let Some(rules) = lost.get(key.0)
        {
            consumed.extend(rules.iter().map(|&(source, program)| {
                DamageInterception::StaticAbilityForAffected {
                    source,
                    program,
                    affected: key.1,
                }
            }));
        }
    }
}

/// A replacement can add the damage of another source to what it replaced, as
/// Eye for an Eye does. A rule that already applied for the replaced damage
/// does not apply to the added damage (rule 614.5). A player who takes other
/// damage in the same event keeps each rule, which that damage still needs.
pub(super) fn follow_added(
    consumed: &mut BTreeSet<DamageInterception>,
    before: &DamageEvent,
    after: &DamageEvent,
    replaced_for: DamageAffected,
) {
    let (before, after) = (totals(before), totals(after));
    let added = after
        .keys()
        .filter(|(source, to)| {
            before
                .keys()
                .all(|(earlier, hit)| earlier != source && hit != to)
        })
        .map(|(_, to)| *to)
        .collect::<BTreeSet<_>>();
    let rules = consumed
        .iter()
        .filter_map(|interception| match *interception {
            DamageInterception::StaticAbilityForAffected {
                source,
                program,
                affected,
            } if affected == replaced_for => Some((source, program)),
            DamageInterception::StaticAbilityForAffected { .. }
            | DamageInterception::Effect(_)
            | DamageInterception::EffectForObject { .. }
            | DamageInterception::DeclineForObject { .. }
            | DamageInterception::StaticAbility { .. }
            | DamageInterception::StaticAbilityForOccurrence { .. }
            | DamageInterception::CounterBacked { .. }
            | DamageInterception::ShieldCounter { .. }
            | DamageInterception::EffectPart { .. } => None,
        })
        .collect::<Vec<_>>();
    for to in added {
        consumed.extend(rules.iter().map(|&(source, program)| {
            DamageInterception::StaticAbilityForAffected {
                source,
                program,
                affected: to,
            }
        }));
    }
}
