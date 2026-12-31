//! A cast Room enters with its chosen door unlocked before entry observation.
use super::room_doors::{ROOM_DOORS_DESIGNATION, ROOM_RULE, RoomDoor, room_faces};
use super::{
    DesignationOccurrenceId, DesignationState, Duration, ObjectRole, ObjectState, RulesSource,
    TypedValue,
};

pub(super) fn initialize(
    old: &ObjectState,
    entering: &mut ObjectState,
    catalog: &vizier_content_magic::DefinitionCatalog,
) {
    let Some((_, door)) = cast_door(old, entering, catalog) else {
        return;
    };
    let value = TypedValue::Integer(
        match door {
            RoomDoor::Left => 1_i64,
            RoomDoor::Right => 2_i64,
        }
        .into(),
    );
    if let Some(index) = entering
        .designations
        .iter()
        .position(|value| value.kind == ROOM_DOORS_DESIGNATION)
    {
        entering.designations.make_vec_mut()[index].value = value;
        return;
    }
    let mut occurrence = DesignationOccurrenceId(entering.created_at.0);
    while entering
        .designations
        .iter()
        .any(|value| value.id == occurrence)
    {
        occurrence.0 = occurrence.0.wrapping_add(1);
    }
    entering.designations.push(DesignationState {
        id: occurrence,
        kind: ROOM_DOORS_DESIGNATION,
        slot: 0,
        value,
        source: RulesSource::Rule(ROOM_RULE),
        created_at: entering.created_at,
        duration: Duration::Permanent,
    });
}

/// The player and door selected by the actual spell incarnation entering as a Room.
/// A put-onto-the-battlefield effect, face-down spell, or unrelated permanent
/// has no cast-door observation. The actor is the spell's controller, not the
/// player who happened to pass priority when the spell resolved.
pub fn cast_door(
    old: &ObjectState,
    entering: &ObjectState,
    catalog: &vizier_content_magic::DefinitionCatalog,
) -> Option<(vizier_core::PlayerId, RoomDoor)> {
    let ObjectRole::Spell(spell) = &old.role else {
        return None;
    };
    if !matches!(entering.role, ObjectRole::Permanent(_)) {
        return None;
    }
    let card = old.representation.card_like()?;
    if card.face.face_down.is_some() {
        return None;
    }
    let faces = room_faces(entering, catalog)?;
    let door = if card.face.face == faces[0] {
        RoomDoor::Left
    } else if card.face.face == faces[1] {
        RoomDoor::Right
    } else {
        return None;
    };
    Some((spell.controller, door))
}
