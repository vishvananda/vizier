//! CR 701.43: exert does not tap, does not prevent other untaps, and
//! remembers the exerting player rather than following later controllers.
use super::{EngineFault, query::RulesQuery};
use crate::state::{
    DesignationOccurrenceId, DesignationState, Duration, EXERTED_DESIGNATION, MagicEventKind,
    ObjectRole, RuleTag, RulesSource, StepKind, TypedValue, ZoneKind,
};
use vizier_core::{ObjectId, PlayerId};

pub(super) fn plan(
    query: RulesQuery<'_>,
    object: ObjectId,
    player: PlayerId,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let Some(state) = query.object(object) else {
        return Ok(());
    };
    if state.location != query.location(ZoneKind::Battlefield, None)
        || !matches!(state.role, ObjectRole::Permanent(_))
    {
        return Ok(());
    }
    let before = mutations
        .iter()
        .rev()
        .find_map(|change| match change {
            MagicEventKind::ObjectDesignationsChanged {
                object: changed,
                after,
                ..
            } if *changed == object => Some(after.clone()),
            _ => None,
        })
        .unwrap_or_else(|| state.designations.clone());
    let mut id = query.next_transaction().0;
    for existing in &before {
        if existing.id.0 >= id {
            id = existing
                .id
                .0
                .checked_add(1)
                .ok_or(EngineFault::EffectIdentity)?;
        }
    }
    let mut after = before.clone();
    after.push(DesignationState {
        id: DesignationOccurrenceId(id),
        kind: EXERTED_DESIGNATION,
        slot: 0,
        value: TypedValue::Player(player),
        source: RulesSource::Rule(RuleTag(701_043)),
        created_at: query.next_timestamp(),
        duration: Duration::UntilNextStep {
            game: query.address().game,
            flow: query.active_flow_id(),
            player,
            step: StepKind::Upkeep,
            created_during: query.active_flow().turn.turn,
        },
    });
    mutations.push(MagicEventKind::ObjectDesignationsChanged {
        object,
        before,
        after,
    });
    Ok(())
}

pub(super) fn restricts_untap(query: RulesQuery<'_>, object: ObjectId) -> bool {
    query.object(object).is_some_and(|state| {
        state.designations.iter().any(|designation| {
            designation.kind == EXERTED_DESIGNATION
                && query
                    .controller(object)
                    .is_some_and(|player| designation.value == TypedValue::Player(player))
                && query.duration_active(&designation.duration)
        })
    })
}

#[cfg(test)]
#[path = "exert_tests.rs"]
pub(super) mod tests;

pub(super) fn can_pay(
    engine: &super::MagicEngine,
    subject: super::in_flight::InFlightSubject,
) -> bool {
    let super::in_flight::InFlightSubject::ActivatedAbility(activation) = subject else {
        return false;
    };
    engine
        .state
        .objects()
        .get(activation.source)
        .is_some_and(|object| {
            object.location == engine.location(ZoneKind::Battlefield, None)
                && matches!(object.role, ObjectRole::Permanent(_))
        })
}
