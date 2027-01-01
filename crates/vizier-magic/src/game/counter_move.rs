//! Magic binds incarnations and counter events; the shared kernel owns the move.
use super::{EngineFault, MagicEngine};
use crate::state::{CounterKindId, MagicEventKind, ObjectReference, ObjectRole, TargetRef};
use vizier_engine::counter_move::{CounterMoveHooks, move_counters};

struct Hooks<'a> {
    engine: &'a MagicEngine,
    source: TargetRef,
    destination: ObjectReference,
    counter: CounterKindId,
    mutations: &'a mut Vec<MagicEventKind>,
}
impl CounterMoveHooks for Hooks<'_> {
    type Error = EngineFault;
    fn subjects_available(&self) -> bool {
        let (TargetRef::Object(source), ObjectReference::Live(destination)) =
            (&self.source, &self.destination)
        else {
            return false;
        };
        // A move that either permanent can't take part in moves nothing
        // (rule 122.5).
        let query = self.engine.rules_query();
        super::forbidden_change::can_remove(query, *source, self.counter)
            && super::forbidden_change::can_receive(query, *destination, self.counter)
            && source != destination && [*source, *destination].iter().all(|id| {
            self.engine.rules_query().object(*id).is_some_and(|object| matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out))
        })
    }
    fn available_counters(&self) -> i64 {
        let TargetRef::Object(source) = self.source else {
            return 0;
        };
        self.mutations
            .iter()
            .rev()
            .find_map(|event| match event {
                MagicEventKind::ObjectCounterChanged {
                    object,
                    kind: changed,
                    after,
                    ..
                } if *object == source && *changed == self.counter => Some(after.get()),
                _ => None,
            })
            .unwrap_or_else(|| {
                self.engine
                    .rules_query()
                    .object(source)
                    .and_then(|object| object.counters.get(&self.counter))
                    .map_or(0, |count| count.get())
            })
    }
    fn remove(&mut self, amount: i64) -> Result<i64, EngineFault> {
        let before = self.available_counters();
        let TargetRef::Object(source) = self.source else {
            return Err(EngineFault::InvalidResolutionEffect);
        };
        super::source_counter::change_kind(
            self.engine.rules_query(),
            &ObjectReference::Live(source),
            self.counter,
            -amount,
            self.mutations,
        )?;
        Ok(before - self.available_counters())
    }
    fn place(&mut self, amount: i64) -> Result<(), EngineFault> {
        super::source_counter::change_kind(
            self.engine.rules_query(),
            &self.destination,
            self.counter,
            amount,
            self.mutations,
        )
    }
}

pub(super) fn plan(
    engine: &MagicEngine,
    action: &super::evaluator::CoreActionEffect,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let super::evaluator::CoreActionEffect::TransferCounters {
        source,
        destination,
        counter,
        count,
    } = action
    else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let kinds: Vec<CounterKindId> = if let Some(counter) = counter {
        vec![*counter]
    } else {
        let TargetRef::Object(donor) = source else {
            return Ok(());
        };
        let Some(donor) = engine.rules_query().object(*donor) else {
            return Ok(());
        };
        donor.counters.keys().copied().collect()
    };
    // Each kind of an every-kind move goes whole, in one batch of changes.
    // Work: one pass over the kinds on the donor.
    for kind in kinds {
        let mut hooks = Hooks {
            engine,
            source: source.clone(),
            destination: destination.clone(),
            counter: kind,
            mutations: &mut *mutations,
        };
        let amount = match counter {
            Some(_) => *count,
            None => hooks.available_counters(),
        };
        move_counters(&mut hooks, amount)?;
    }
    Ok(())
}

/// Each selected recipient gets one transfer in the same resolution batch.
/// The hooks read earlier staged removals from this donor, so a later share
/// cannot spend the same counters again (rule 122.5).
pub(super) fn distribute(
    engine: &MagicEngine,
    donor: vizier_core::ObjectId,
    changes: &[(vizier_core::ObjectId, CounterKindId, i64)],
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    for &(recipient, counter, number) in changes {
        let mut hooks = Hooks {
            engine,
            source: TargetRef::Object(donor),
            destination: ObjectReference::Live(recipient),
            counter,
            mutations: &mut *mutations,
        };
        move_counters(&mut hooks, number)?;
    }
    Ok(())
}

/// Move the named number of each kind from each permanent onto one
/// destination. Each permanent loses its counters first, then the counters of
/// one kind are put together, so a rule that changes a placement changes it
/// once (rules 122.5 and 614.1). Work: one pass over the changes.
pub(super) fn gather(
    engine: &MagicEngine,
    changes: &[(vizier_core::ObjectId, CounterKindId, i64)],
    destination: &ObjectReference,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let mut totals = std::collections::BTreeMap::<CounterKindId, i64>::new();
    for &(source, counter, number) in changes {
        let mut hooks = Hooks {
            engine,
            source: TargetRef::Object(source),
            destination: destination.clone(),
            counter,
            mutations: &mut *mutations,
        };
        let number = number.min(hooks.available_counters());
        if number > 0 && hooks.subjects_available() {
            let removed = hooks.remove(number)?;
            let total = totals.entry(counter).or_insert(0);
            *total = total.saturating_add(removed);
        }
    }
    for (counter, total) in totals {
        super::source_counter::change_kind(
            engine.rules_query(),
            destination,
            counter,
            total,
            mutations,
        )?;
    }
    Ok(())
}

pub(super) fn available(engine: &MagicEngine, ability: &crate::state::StackAbilityState) -> bool {
    let ObjectReference::Live(source) = ability.source else {
        return false;
    };
    let Some(crate::state::TypedValue::Object(destination)) = ability.captured.first() else {
        return false;
    };
    let Some((counter, count)) = engine
        .pack
        .catalog()
        .program(ability.program)
        .and_then(vizier_content_magic::decode_counter_move)
    else {
        return false;
    };
    let mut mutations = Vec::new();
    let hooks = Hooks {
        engine,
        source: TargetRef::Object(source),
        destination: destination.clone(),
        counter: super::source_counter::kind_id(counter),
        mutations: &mut mutations,
    };
    hooks.subjects_available() && hooks.available_counters() >= i64::from(count)
}
