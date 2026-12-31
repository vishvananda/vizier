//! The numbers of a casting that a permanent keeps: how many times it was
//! kicked (rule 702.33d) and the value of X (rule 107.3m).
//!
//! A spell keeps them in its casting choices. The permanent that it becomes
//! keeps each in one designation, which leaves with the object (rule 400.7d).
//! Every reader of the spell or permanent reads them here. The work is linear
//! in the designations of one object.

#![forbid(clippy::wildcard_enum_match_arm)]

use super::EngineFault;
use crate::state::{
    CAST_X_DESIGNATION, DesignationKindId, DesignationOccurrenceId, DesignationState, Duration,
    GameInt, KICKER_DESIGNATION, ObjectRole, ObjectState, RuleTag, RulesSource, Timestamp,
    TypedValue, VariableId,
};

pub(crate) const RULE: RuleTag = RuleTag(70_233);
pub(crate) const CAST_X_RULE: RuleTag = RuleTag(107_013);

/// An object that was not cast, or was cast without kicker, gives zero.
pub(crate) fn times_kicked(object: &ObjectState) -> u32 {
    if let ObjectRole::Spell(spell) = &object.role {
        return spell.choices.times_kicked;
    }
    object
        .designations
        .iter()
        .find_map(|designation| {
            if designation.kind == KICKER_DESIGNATION
                && let TypedValue::Integer(times) = designation.value
            {
                u32::try_from(times.get()).ok()
            } else {
                None
            }
        })
        .unwrap_or(0)
}

/// The value of X of a spell, or of the permanent that it became. Another
/// object gives zero (rule 107.3g).
pub(crate) fn cast_x(object: &ObjectState) -> i64 {
    let value = if let ObjectRole::Spell(spell) = &object.role {
        spell.cost.chosen_variables.get(&VariableId(0)).copied()
    } else {
        object.designations.iter().find_map(|designation| {
            if designation.kind == CAST_X_DESIGNATION
                && let TypedValue::Integer(value) = designation.value
            {
                Some(value)
            } else {
                None
            }
        })
    };
    value.map_or(0, GameInt::get)
}

/// The X of a permanent that was turned face up: the X that was paid, or none.
pub(super) fn turned_up_x(
    engine: &super::MagicEngine,
    object: vizier_core::ObjectId,
    x: i64,
) -> Result<Option<crate::state::MagicEventKind>, EngineFault> {
    let Some(state) = engine.state.objects().get(object) else {
        return Ok(None);
    };
    let before = state.designations.clone();
    let mut after = before.clone();
    after.retain(|designation| designation.kind != CAST_X_DESIGNATION);
    record(
        after.make_vec_mut(),
        CAST_X_DESIGNATION,
        CAST_X_RULE,
        x,
        engine.state.next_timestamp,
    )?;
    after.normalize();
    Ok(
        (before != after).then(|| crate::state::MagicEventKind::ObjectDesignationsChanged {
            object,
            before,
            after,
        }),
    )
}

/// The card that cycling discards keeps the X that its cycling cost announced,
/// for the abilities that trigger as it is cycled (rule 702.29c).
pub(super) fn cycled_x(
    request: &mut crate::state::ZoneChangeRequest,
    choices: &crate::state::StackChoices,
    created_at: Timestamp,
) -> Result<(), EngineFault> {
    let cycling = crate::state::ZoneMoveReason::Discard(crate::state::DiscardCause::Cycling);
    match choices.variables.get(&VariableId(0)) {
        Some(x) if request.reason == cycling => record(
            &mut request.entering_designations,
            CAST_X_DESIGNATION,
            CAST_X_RULE,
            x.get(),
            created_at,
        ),
        Some(_) | None => Ok(()),
    }
}

/// The records that the permanent of `spell` enters with.
pub(super) fn entry(
    spell: &ObjectState,
    created_at: Timestamp,
    designations: &mut Vec<DesignationState>,
) -> Result<(), EngineFault> {
    let times = i64::from(times_kicked(spell));
    for (kind, rule, value) in [
        (KICKER_DESIGNATION, RULE, times),
        (CAST_X_DESIGNATION, CAST_X_RULE, cast_x(spell)),
    ] {
        record(designations, kind, rule, value, created_at)?;
    }
    Ok(())
}

fn record(
    designations: &mut Vec<DesignationState>,
    kind: DesignationKindId,
    rule: RuleTag,
    value: i64,
    created_at: Timestamp,
) -> Result<(), EngineFault> {
    if value == 0
        || designations
            .iter()
            .any(|designation| designation.kind == kind)
    {
        return Ok(());
    }
    let id = designations
        .iter()
        .map(|designation| designation.id.0)
        .max()
        .unwrap_or(0)
        .checked_add(1)
        .ok_or(EngineFault::ProgramEvaluation)?;
    designations.push(DesignationState {
        id: DesignationOccurrenceId(id),
        kind,
        slot: 0,
        value: TypedValue::Integer(GameInt::new(value)),
        source: RulesSource::Rule(rule),
        created_at,
        duration: Duration::Permanent,
    });
    Ok(())
}
