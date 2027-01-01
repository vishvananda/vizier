//! A player noted by an ability as it resolves (CR 607, 608.2b).
//! Slots 2n and 2n+1 hold the writing definition and its public player.
//! The face admits one link. A different face on the same object must not
//! inherit it. The object itself supplies the incarnation (CR 400.7).
#![forbid(clippy::wildcard_enum_match_arm)]
use super::EngineFault;
use super::core_action_plan::CoreActionSource;
use super::evaluator::RuntimeLookup;
use super::query::RulesQuery;
use crate::state::{
    DesignationKindId, DesignationOccurrenceId, DesignationState, Duration, MagicEventKind,
    ObjectReference, ObjectRole, RuleTag, RulesSource, TypedValue,
};
use vizier_content_magic::{
    AbilityDefId, AbilityOwner, AbilityZone, DefinitionCatalog, TriggerEventKind, TriggerSubject,
};
use vizier_core::PlayerId;
use vizier_rules::{ActionKind, Capability};

pub(super) const MARKER: DesignationKindId = DesignationKindId(70_532);
const RULE: RuleTag = RuleTag(70_532);

fn writer(catalog: &DefinitionCatalog, ability: AbilityDefId) -> Option<AbilityOwner> {
    let definition = catalog.ability(ability)?;
    let trigger = definition.trigger.as_ref()?;
    let program = catalog.program(definition.programs.resolution?)?;
    (trigger.subject == TriggerSubject::Source
        && trigger.event == TriggerEventKind::ZoneChange
        && trigger.to_zone == Some(AbilityZone::Battlefield)
        && program
            .required_capabilities
            .contains(&Capability::CoreAction(ActionKind::RememberPlayer)))
    .then_some(definition.owner)
}

/// Check pair structure and provenance on both sides of the recipient boundary.
/// A lone player, an unrelated ability and a second entry for one face all fail.
pub(super) fn valid(catalog: &DefinitionCatalog, values: &[DesignationState]) -> bool {
    let mut rows = values.iter().filter(|row| row.kind == MARKER);
    let mut seen = std::collections::BTreeSet::new();
    while let Some(first) = rows.next() {
        let Some(second) = rows.next() else {
            return false;
        };
        let TypedValue::AbilityDefinition(ability) = first.value else {
            return false;
        };
        let Some(owner) = writer(catalog, ability) else {
            return false;
        };
        if !matches!(second.value, TypedValue::Player(_))
            || first.source != RulesSource::Rule(RULE)
            || second.source != first.source
            || first.duration != Duration::Permanent
            || second.duration != Duration::Permanent
            || first.created_at != second.created_at
            || usize::from(first.slot) != seen.len() * 2
            || first.slot.checked_add(1) != Some(second.slot)
            || !seen.insert(owner)
        {
            return false;
        }
    }
    true
}

fn link(
    catalog: &DefinitionCatalog,
    values: &[DesignationState],
    owner: AbilityOwner,
) -> Option<u16> {
    values.iter().find_map(|row| {
        if row.kind == MARKER
            && let TypedValue::AbilityDefinition(ability) = row.value
            && catalog.ability(ability)?.owner == owner
        {
            return Some(row.slot);
        }
        None
    })
}

pub(super) fn record(
    query: RulesQuery<'_>,
    source: &CoreActionSource<'_>,
    player: PlayerId,
) -> Result<Option<MagicEventKind>, EngineFault> {
    // A note cannot update a snapshot. The next instruction still runs.
    let ObjectReference::Live(id) = source.source else {
        return Ok(None);
    };
    let Some(object) = query.object(id) else {
        return Ok(None);
    };
    let stack = query
        .reference_object(&source.stack_object)
        .ok_or(EngineFault::InvalidResolutionEffect)?;
    let ObjectRole::StackAbility(ability) = &stack.role else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let catalog = query.pack.catalog();
    let owner = writer(catalog, ability.definition).ok_or(EngineFault::AbilityDefinition)?;
    let before = &object.designations;
    if ability.source != source.source
        || ability.choices.targets().next() != Some(&crate::state::TargetRef::Player(player))
        || !matches!(object.role, ObjectRole::Permanent(_))
        || query.player(player).is_none()
        || !valid(catalog, before)
    {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let mut after = before.to_vec();
    let slot = if let Some(slot) = link(catalog, before, owner) {
        after.retain(|row| row.kind != MARKER || row.slot / 2 != slot / 2);
        slot
    } else {
        u16::try_from(before.iter().filter(|row| row.kind == MARKER).count())
            .map_err(|_| EngineFault::EffectIdentity)?
    };
    let mut next = before
        .iter()
        .map(|row| row.id.0)
        .max()
        .unwrap_or(0)
        .max(query.next_transaction().0);
    let index = after
        .iter()
        .position(|row| row.kind == MARKER && row.slot > slot)
        .unwrap_or(after.len());
    for (offset, value) in [
        TypedValue::AbilityDefinition(ability.definition),
        TypedValue::Player(player),
    ]
    .into_iter()
    .enumerate()
    {
        next = next.checked_add(1).ok_or(EngineFault::EffectIdentity)?;
        after.insert(
            index + offset,
            DesignationState {
                id: DesignationOccurrenceId(next),
                kind: MARKER,
                slot: slot
                    .checked_add(u16::try_from(offset).map_err(|_| EngineFault::EffectIdentity)?)
                    .ok_or(EngineFault::EffectIdentity)?,
                value,
                source: RulesSource::Rule(RULE),
                created_at: query.next_timestamp(),
                duration: Duration::Permanent,
            },
        );
    }
    Ok(Some(MagicEventKind::ObjectDesignationsChanged {
        object: id,
        before: before.clone(),
        after: after.into(),
    }))
}

/// The source of a departure trigger is the retired object. Its snapshot stays
/// fixed even if the card returns before this ability resolves (CR 603.10a).
pub(super) fn read(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    reader: AbilityDefId,
) -> RuntimeLookup<PlayerId> {
    let catalog = query.pack.catalog();
    let Some(definition) = catalog.ability(reader) else {
        return RuntimeLookup::Unavailable;
    };
    let Some(object) = query.reference_object(source) else {
        return RuntimeLookup::Unavailable;
    };
    let values = &object.designations;
    if !valid(catalog, values) {
        return RuntimeLookup::Unavailable;
    }
    let Some(slot) = link(catalog, values, definition.owner) else {
        return RuntimeLookup::Absent;
    };
    RuntimeLookup::from_complete(values.iter().find_map(|row| {
        if row.kind == MARKER
            && row.slot == slot + 1
            && let TypedValue::Player(player) = row.value
        {
            return Some(player);
        }
        None
    }))
}
