//! Graph handles in the identity fields of shared production messages. Each
//! namespace has one fixed shape, so decoding can map an identity back to its
//! handle and reject one that no graph could have produced.
use vizier_core::{EventSeq, ObjectId};
use vizier_magic::state::{
    AbilityInstanceId, BandId, CardComponentId, CombatId, DesignationOccurrenceId, Duration,
    EffectId, FlowId, GameInstanceId, LastKnownId, ObjectReference, RelationEndpoint,
    RelationSnapshot, RulesSource, Timestamp, TurnId, TurnIdRef, TypedValue,
};
use vizier_magic::{
    AnalysisHandle, SemanticBandHandle, SemanticCombatHandle, SemanticCostSource,
    SemanticDesignationHandle, SemanticDuration, SemanticEffectHandle, SemanticEvent,
    SemanticObjectReference, SemanticRepresentationComponent, SemanticSnapshotHandle,
    SemanticStoredValue, SemanticTimestamp, SemanticTurn,
};

use super::{WireError, WireErrorKind};

pub(super) type Wired<T> = Result<T, WireError>;

/// Generation of an object identity naming a live handle.
const LIVE: u32 = 1;
/// Generation of a relation endpoint naming a retained snapshot.
const RETAINED: u32 = 2;

pub(super) fn invalid(field: &'static str) -> WireError {
    WireError::new(WireErrorKind::InvalidId, field)
}

fn small(value: u64, field: &'static str) -> Wired<u32> {
    u32::try_from(value)
        .ok()
        .filter(|value| *value != 0)
        .ok_or_else(|| invalid(field))
}

/// The active game and flow travel as the first identities.
pub(super) fn game() -> GameInstanceId {
    GameInstanceId::from_index(0)
}

pub(super) fn flow() -> FlowId {
    FlowId::from_parts(0, LIVE)
}

pub(super) fn object(handle: AnalysisHandle) -> Wired<ObjectId> {
    Ok(ObjectId::from_parts(small(handle.0, "graph.object")?, LIVE))
}

pub(super) fn handle(id: ObjectId) -> Wired<AnalysisHandle> {
    if id.generation != LIVE || id.slot == 0 {
        return Err(invalid("graph.object"));
    }
    Ok(AnalysisHandle(u64::from(id.slot)))
}

pub(super) fn reference(value: &SemanticObjectReference) -> Wired<ObjectReference> {
    Ok(match value {
        SemanticObjectReference::Present(present) => ObjectReference::Live(object(*present)?),
        SemanticObjectReference::Snapshot(snapshot) => ObjectReference::LastKnown(
            LastKnownId::from_index(small(snapshot.0, "graph.snapshot")?),
        ),
    })
}

pub(super) fn semantic_reference(value: &ObjectReference) -> Wired<SemanticObjectReference> {
    Ok(match value {
        ObjectReference::Live(id) => SemanticObjectReference::Present(handle(*id)?),
        ObjectReference::LastKnown(id) => {
            if id.index() == 0 {
                return Err(invalid("graph.snapshot"));
            }
            SemanticObjectReference::Snapshot(SemanticSnapshotHandle(u64::from(id.index())))
        }
    })
}

pub(super) fn source(value: &SemanticCostSource) -> Wired<RulesSource> {
    Ok(match value {
        SemanticCostSource::Object(value) => RulesSource::Object(reference(value)?),
        SemanticCostSource::Ability(ability) => RulesSource::Ability(AbilityInstanceId(u64::from(
            small(ability.0, "graph.ability")?,
        ))),
        SemanticCostSource::Rule(rule) => RulesSource::Rule(*rule),
        SemanticCostSource::Format(rule) => RulesSource::Format(*rule),
    })
}

pub(super) fn semantic_source(value: &RulesSource) -> Wired<SemanticCostSource> {
    Ok(match value {
        RulesSource::Object(value) => SemanticCostSource::Object(semantic_reference(value)?),
        RulesSource::Ability(ability) => SemanticCostSource::Ability(
            vizier_magic::SemanticAbilityHandle(u64::from(small(ability.0, "graph.ability")?)),
        ),
        RulesSource::Rule(rule) => SemanticCostSource::Rule(*rule),
        RulesSource::Format(rule) => SemanticCostSource::Format(*rule),
    })
}

pub(super) fn effect(value: SemanticEffectHandle) -> Wired<EffectId> {
    Ok(EffectId::from_parts(small(value.0, "graph.effect")?, LIVE))
}

pub(super) fn semantic_effect(value: EffectId) -> Wired<SemanticEffectHandle> {
    if value.generation != LIVE || value.slot == 0 {
        return Err(invalid("graph.effect"));
    }
    Ok(SemanticEffectHandle(u64::from(value.slot)))
}

pub(super) fn component(value: SemanticRepresentationComponent) -> Wired<CardComponentId> {
    Ok(CardComponentId::from_index(small(
        value.0,
        "graph.component",
    )?))
}

pub(super) fn semantic_component(value: CardComponentId) -> Wired<SemanticRepresentationComponent> {
    if value.index() == 0 {
        return Err(invalid("graph.component"));
    }
    Ok(SemanticRepresentationComponent(u64::from(value.index())))
}

pub(super) const fn timestamp(value: SemanticTimestamp) -> Timestamp {
    Timestamp(value.0)
}

pub(super) const fn semantic_timestamp(value: Timestamp) -> SemanticTimestamp {
    SemanticTimestamp(value.0)
}

pub(super) const fn event(value: SemanticEvent) -> EventSeq {
    EventSeq(value.0)
}

pub(super) const fn semantic_event(value: EventSeq) -> SemanticEvent {
    vizier_magic::SemanticPaymentEvent(value.0)
}

pub(super) const fn turn(value: SemanticTurn) -> TurnId {
    TurnId(value.0)
}

pub(super) const fn semantic_turn(value: TurnId) -> SemanticTurn {
    SemanticTurn(value.0)
}

pub(super) const fn combat(value: SemanticCombatHandle) -> CombatId {
    CombatId(value.0)
}

pub(super) const fn semantic_combat(value: CombatId) -> SemanticCombatHandle {
    SemanticCombatHandle(value.0)
}

pub(super) const fn band(value: SemanticBandHandle) -> BandId {
    BandId(value.0)
}

pub(super) const fn semantic_band(value: BandId) -> SemanticBandHandle {
    SemanticBandHandle(value.0)
}

pub(super) const fn designation(value: SemanticDesignationHandle) -> DesignationOccurrenceId {
    DesignationOccurrenceId(value.0)
}

pub(super) const fn semantic_designation(
    value: DesignationOccurrenceId,
) -> SemanticDesignationHandle {
    SemanticDesignationHandle(value.0)
}

pub(super) fn value(value: &SemanticStoredValue) -> Wired<TypedValue> {
    value.try_map_references(reference, |never| match *never {})
}

pub(super) fn semantic_value(value: &TypedValue) -> Wired<SemanticStoredValue> {
    value.try_map_references(semantic_reference, |_| Err(invalid("graph.value")))
}

pub(super) fn duration(value: &SemanticDuration) -> Wired<Duration> {
    value.try_map_references(
        reference,
        |time| Ok(timestamp(*time)),
        |value| Ok(event(*value)),
        |(), (), value| {
            Ok(TurnIdRef {
                game: game(),
                flow: flow(),
                turn: turn(*value),
            })
        },
    )
}

pub(super) fn semantic_duration(value: &Duration) -> Wired<SemanticDuration> {
    value.try_map_references(
        semantic_reference,
        |time| Ok(semantic_timestamp(*time)),
        |value| Ok(semantic_event(*value)),
        |active, current, value| {
            if *active != game() || *current != flow() {
                return Err(invalid("graph.duration.scope"));
            }
            Ok(TurnIdRef {
                game: (),
                flow: (),
                turn: semantic_turn(*value),
            })
        },
    )
}

/// A relation endpoint's object is live or retained; the generation tells
/// which, since endpoints carry bare object identities.
pub(super) fn endpoint(
    value: &RelationEndpoint<SemanticObjectReference>,
) -> Wired<RelationEndpoint> {
    Ok(match value {
        RelationEndpoint::Object(SemanticObjectReference::Present(present)) => {
            RelationEndpoint::Object(object(*present)?)
        }
        RelationEndpoint::Object(SemanticObjectReference::Snapshot(snapshot)) => {
            RelationEndpoint::Object(ObjectId::from_parts(
                small(snapshot.0, "graph.relation")?,
                RETAINED,
            ))
        }
        RelationEndpoint::Player(player) => RelationEndpoint::Player(*player),
        _ => return Err(invalid("graph.relation")),
    })
}

pub(super) fn semantic_endpoint(
    value: &RelationEndpoint,
) -> Wired<RelationEndpoint<SemanticObjectReference>> {
    Ok(match value {
        RelationEndpoint::Object(id) if id.generation == RETAINED && id.slot != 0 => {
            RelationEndpoint::Object(SemanticObjectReference::Snapshot(SemanticSnapshotHandle(
                u64::from(id.slot),
            )))
        }
        RelationEndpoint::Object(id) => {
            RelationEndpoint::Object(SemanticObjectReference::Present(handle(*id)?))
        }
        RelationEndpoint::Player(player) => RelationEndpoint::Player(*player),
        _ => return Err(invalid("graph.relation")),
    })
}

pub(super) fn snapshot(
    value: &RelationSnapshot<SemanticObjectReference>,
) -> Wired<RelationSnapshot> {
    value.try_map_endpoints(endpoint)
}

pub(super) fn semantic_snapshot(
    value: &RelationSnapshot,
) -> Wired<RelationSnapshot<SemanticObjectReference>> {
    value.try_map_endpoints(semantic_endpoint)
}
