use super::query::RulesQuery;
use vizier_core::ObjectId;

use super::{EngineFault, MagicEngine};
use crate::state::{
    CHOSEN_INTEGER_DESIGNATION, DesignationOccurrenceId, DesignationState, Duration,
    MagicEventKind, ObjectReference, RulesSource, StackAbilityState, TargetRef, TypedValue,
};

pub(super) fn note_paid_mana_kind(
    engine: &MagicEngine,
    ability: &StackAbilityState,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let Some(slot) = engine
        .pack
        .catalog()
        .ability(ability.definition)
        .and_then(|definition| definition.activation.as_ref())
        .and_then(|activation| activation.notes_mana_kind_slot)
    else {
        return Ok(());
    };
    let ObjectReference::Live(source) = ability.source else {
        return Ok(());
    };
    let query = engine.rules_query();
    let Some(object) = query.object(source) else {
        return Ok(());
    };
    if matches!(&object.role, crate::state::ObjectRole::Permanent(permanent) if permanent.phased_out)
    {
        return Ok(());
    }
    let mut spent = ability
        .payment
        .payments
        .iter()
        .filter(|paid| paid.amount.get() > 0);
    let mana = spent.next().ok_or(EngineFault::AbilityDefinition)?;
    if mana.amount.get() != 1 || spent.next().is_some() {
        return Err(EngineFault::AbilityDefinition);
    }
    append_replacement(
        query,
        source,
        slot,
        super::payment::mana_kind_tag(mana.kind),
        RulesSource::Ability(ability.instance),
        mutations,
    )
}

pub(super) fn current<'a>(
    query: impl Into<RulesQuery<'a>>,
    object: &ObjectReference,
    slot: i64,
    default: i64,
) -> Option<i64> {
    let slot = u16::try_from(slot).ok()?;
    let object = query.into().reference_object(object)?;
    Some(object.stored_integer(slot, default.into()).get())
}

pub(super) fn mutation<'a>(
    engine: impl Into<RulesQuery<'a>>,
    target: &TargetRef,
    slot: u16,
    value: i64,
    source: RulesSource,
) -> Result<MagicEventKind, EngineFault> {
    let engine = engine.into();
    let TargetRef::Object(object) = target else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    replace(engine, *object, slot, value, source)
}

pub(super) fn spell_mutation<'a>(
    engine: impl Into<RulesQuery<'a>>,
    target: &TargetRef,
    slot: u16,
    value: i64,
    source: ObjectId,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let engine = engine.into();
    effect_mutation(
        engine,
        target,
        slot,
        value,
        RulesSource::Object(ObjectReference::Live(source)),
    )
}

pub(super) fn effect_mutation<'a>(
    engine: impl Into<RulesQuery<'a>>,
    target: &TargetRef,
    slot: u16,
    value: i64,
    source: RulesSource,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let engine = engine.into();
    let TargetRef::Object(object) = target else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let Some(object) = engine.object(*object) else {
        return Ok(None);
    };
    if matches!(&object.role, crate::state::ObjectRole::Permanent(permanent) if permanent.phased_out)
    {
        return Ok(None);
    }
    mutation(engine, target, slot, value, source).map(Some)
}

/// Appends the mutation that stores `value` in `slot` on `object`, continuing
/// from any designation change already staged in `mutations`.
///
/// One transaction may change an object's designations more than once, and
/// each event carries the whole list, so a later change must start from the
/// staged one rather than from committed state.
pub(super) fn append_replacement<'a>(
    engine: impl Into<RulesQuery<'a>>,
    object: ObjectId,
    slot: u16,
    value: i64,
    source: RulesSource,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let engine = engine.into();
    let staged = mutations
        .iter()
        .rev()
        .find_map(|event| match event {
            MagicEventKind::ObjectDesignationsChanged {
                object: changed,
                after,
                ..
            } if *changed == object => Some(after.clone()),
            _ => None,
        })
        .map_or_else(
            || {
                engine
                    .object(object)
                    .ok_or(EngineFault::InvalidResolutionEffect)
                    .map(|state| state.designations.clone())
            },
            Ok,
        )?;
    mutations.push(replace_in(engine, object, staged, slot, value, source));
    Ok(())
}

fn replace<'a>(
    engine: impl Into<RulesQuery<'a>>,
    object: ObjectId,
    slot: u16,
    value: i64,
    source: RulesSource,
) -> Result<MagicEventKind, EngineFault> {
    let engine = engine.into();
    let before = engine
        .object(object)
        .ok_or(EngineFault::InvalidResolutionEffect)?
        .designations
        .clone();
    Ok(replace_in(engine, object, before, slot, value, source))
}

fn replace_in<'a>(
    engine: impl Into<RulesQuery<'a>>,
    object: ObjectId,
    before: crate::state::SharedDesignationSet,
    slot: u16,
    value: i64,
    source: RulesSource,
) -> MagicEventKind {
    let engine = engine.into();
    let mut after = before.to_vec();
    if let Some(designation) = after.iter_mut().find(|designation| {
        designation.kind == CHOSEN_INTEGER_DESIGNATION && designation.slot == slot
    }) {
        designation.value = TypedValue::Integer(value.into());
        designation.source = source;
    } else {
        // Several sources may store an integer in one payment transaction.
        // Pick an unused occurrence even if an earlier one used this ID.
        let mut id = DesignationOccurrenceId(engine.next_transaction().0);
        while before.iter().any(|designation| designation.id == id) {
            id.0 = id.0.wrapping_add(1);
        }
        after.push(DesignationState {
            id,
            kind: CHOSEN_INTEGER_DESIGNATION,
            slot,
            value: TypedValue::Integer(value.into()),
            source,
            created_at: engine.next_timestamp(),
            duration: Duration::Permanent,
        });
    }
    MagicEventKind::ObjectDesignationsChanged {
        object,
        before,
        after: after.into(),
    }
}
