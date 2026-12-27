//! Room door designations are incarnation state, not counters or copiable values.
//! This transition contract is shared by paid unlocks and unlocking effects.

pub use vizier_content_magic::{RoomDoor, RoomUnlock};

/// A new Room incarnation starts with both doors locked. Casting a half
/// subsequently unlocks that door as it enters; putting it onto the battlefield
/// without casting it leaves this default unchanged.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct RoomDoors {
    left: bool,
    right: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoomDoorChange {
    pub doors: RoomDoors,
    pub changed: bool,
    /// Emit one full-unlock observation for this transition, never one per door.
    pub fully_unlocked: bool,
}

/// A single successful unlock, retaining the player who performed the rule action.
///
/// This is a planning value, not a persisted event. A redundant unlock has no
/// transition and cannot produce either a door or a full-unlock observation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RoomUnlockTransition {
    pub player: vizier_core::PlayerId,
    pub before: RoomDoors,
    pub change: RoomDoorChange,
}

impl RoomUnlockTransition {
    #[must_use]
    pub fn new(
        before: RoomDoors,
        selection: RoomUnlock,
        player: vizier_core::PlayerId,
    ) -> Option<Self> {
        Self::from_doors(before, before.unlock(selection).doors, player)
    }

    /// Accept only a nonempty unlock delta. Replay can use the same predicate
    /// after checking that `before` is the object's current designation.
    #[must_use]
    pub fn from_doors(
        before: RoomDoors,
        after: RoomDoors,
        player: vizier_core::PlayerId,
    ) -> Option<Self> {
        if before == after || before.bits() & !after.bits() != 0 {
            return None;
        }
        Some(Self {
            player,
            before,
            change: RoomDoorChange {
                doors: after,
                changed: true,
                fully_unlocked: !before.is_fully_unlocked() && after.is_fully_unlocked(),
            },
        })
    }

    pub fn newly_unlocked(self) -> impl Iterator<Item = RoomDoor> {
        self.change.newly_unlocked(self.before)
    }
}

impl RoomDoorChange {
    /// The doors that changed from locked to unlocked, in face order.
    /// Locking, redundant unlocks, and unlocks of an already-open door do not
    /// produce an unlock observation for that door.
    pub fn newly_unlocked(self, before: RoomDoors) -> impl Iterator<Item = RoomDoor> {
        [RoomDoor::Left, RoomDoor::Right]
            .into_iter()
            .filter(move |door| !before.is_unlocked(*door) && self.doors.is_unlocked(*door))
    }
}

impl RoomDoors {
    #[must_use]
    pub const fn bits(self) -> i64 {
        (self.left as i64) | ((self.right as i64) << 1)
    }
    #[must_use]
    pub const fn from_bits(bits: i64) -> Option<Self> {
        if bits >= 0 && bits <= 3 {
            Some(Self {
                left: bits & 1 != 0,
                right: bits & 2 != 0,
            })
        } else {
            None
        }
    }

    #[must_use]
    pub const fn is_unlocked(self, door: RoomDoor) -> bool {
        match door {
            RoomDoor::Left => self.left,
            RoomDoor::Right => self.right,
        }
    }

    #[must_use]
    pub const fn is_fully_unlocked(self) -> bool {
        self.left && self.right
    }

    #[must_use]
    pub fn unlock(self, selection: RoomUnlock) -> RoomDoorChange {
        let mut doors = self;
        match selection {
            RoomUnlock::Door(RoomDoor::Left) => doors.left = true,
            RoomUnlock::Door(RoomDoor::Right) => doors.right = true,
            RoomUnlock::Both => {
                doors.left = true;
                doors.right = true;
            }
        }
        RoomDoorChange {
            doors,
            changed: doors != self,
            fully_unlocked: !self.is_fully_unlocked() && doors.is_fully_unlocked(),
        }
    }

    #[must_use]
    pub fn lock(self, door: RoomDoor) -> RoomDoorChange {
        let mut doors = self;
        match door {
            RoomDoor::Left => doors.left = false,
            RoomDoor::Right => doors.right = false,
        }
        RoomDoorChange {
            doors,
            changed: doors != self,
            fully_unlocked: false,
        }
    }
}

pub const ROOM_DOORS_DESIGNATION: super::DesignationKindId = super::DesignationKindId(19);
pub const ROOM_RULE: super::RuleTag = super::RuleTag(709_005);
pub(crate) fn designated(values: &[super::DesignationState]) -> RoomDoors {
    values
        .iter()
        .find_map(|value| {
            if value.kind == ROOM_DOORS_DESIGNATION
                && let super::TypedValue::Integer(bits) = value.value
            {
                RoomDoors::from_bits(bits.get())
            } else {
                None
            }
        })
        .unwrap_or_default()
}

pub(crate) fn room_faces(
    object: &super::ObjectState,
    catalog: &vizier_content_magic::DefinitionCatalog,
) -> Option<[vizier_content_magic::FaceDefId; 2]> {
    representation_room_faces(catalog, &object.representation)
}

/// The two halves of the Room that the values of `representation` are of. A
/// copy of a Room has the existence of each half (rule 709.5b): its copiable
/// values state an unlock ability, and the card of that ability has the halves.
/// A face-down permanent has no halves.
pub(crate) fn representation_room_faces(
    catalog: &vizier_content_magic::DefinitionCatalog,
    representation: &super::Representation,
) -> Option<[vizier_content_magic::FaceDefId; 2]> {
    let card = representation.card_like()?;
    if card.face.face_down.is_some() {
        return None;
    }
    let unlocks = |id: &vizier_content_magic::AbilityDefId| {
        vizier_content_magic::room_unlock_selection(catalog, *id).is_some()
    };
    let card = if let Some(copy) = &card.copy {
        let ability = copy.copiable.abilities.iter().find(|id| unlocks(id))?;
        match catalog.ability(*ability)?.owner {
            vizier_content_magic::AbilityOwner::Face(face) => catalog.face(face)?.card,
            vizier_content_magic::AbilityOwner::Token(_) => return None,
        }
    } else {
        card.card_definition()?
    };
    let definition = catalog.card(card)?;
    if definition.layout != vizier_content_magic::Layout::Split {
        return None;
    }
    let faces: [vizier_content_magic::FaceDefId; 2] =
        definition.faces.as_slice().try_into().ok()?;
    faces
        .iter()
        .all(|face| {
            catalog
                .face(*face)
                .is_some_and(|face| face.abilities.iter().any(unlocks))
        })
        .then_some(faces)
}

/// The abilities that a source index selects candidates from. A Room
/// permanent can have the abilities of each half (rule 709.5), and its
/// copiable values name the first half only. The evaluation reads the
/// abilities of the unlocked doors.
pub(crate) fn candidate_ability_ids<'a>(
    object: &'a super::ObjectState,
    catalog: &'a vizier_content_magic::DefinitionCatalog,
    rules: &super::CharacteristicRules,
) -> Result<std::borrow::Cow<'a, [vizier_content_magic::AbilityDefId]>, super::CharacteristicError>
{
    let mut abilities = super::characteristics::copiable_ability_ids(object, catalog, rules)?;
    // A perpetually gained ability is on the card, in every zone.
    if !object.designations.is_empty() {
        for ability in super::perpetual::granted_abilities(&object.designations) {
            if !abilities.contains(&ability) {
                abilities.to_mut().push(ability);
            }
        }
    }
    if rules.no_rooms || !matches!(object.role, super::ObjectRole::Permanent(_)) {
        return Ok(abilities);
    }
    let Some(faces) = room_faces(object, catalog) else {
        return Ok(abilities);
    };
    let mut abilities = abilities.into_owned();
    for face in faces.iter().filter_map(|face| catalog.face(*face)) {
        for ability in &face.abilities {
            if !abilities.contains(ability) {
                abilities.push(*ability);
            }
        }
    }
    Ok(std::borrow::Cow::Owned(abilities))
}

/// The abilities of a Room with both halves. A copy keeps each ability that an
/// exception of the copy effect added to the copied values (rules 707.2 and
/// 707.9a).
pub(crate) fn ability_ids(
    catalog: &vizier_content_magic::DefinitionCatalog,
    representation: &super::Representation,
    faces: [vizier_content_magic::FaceDefId; 2],
) -> Vec<vizier_content_magic::AbilityDefId> {
    let mut abilities: Vec<_> = faces
        .iter()
        .filter_map(|face| catalog.face(*face))
        .flat_map(|face| face.abilities.iter().copied())
        .collect();
    let copy = representation
        .card_like()
        .and_then(|card| card.copy.as_deref());
    if let Some(copy) = copy {
        let added = |id: &&vizier_content_magic::AbilityDefId| !abilities.contains(id);
        let added: Vec<_> = copy
            .copiable
            .abilities
            .iter()
            .filter(added)
            .copied()
            .collect();
        abilities.extend(added);
    }
    abilities
}

pub(crate) fn apply(
    object: &super::ObjectState,
    catalog: &vizier_content_magic::DefinitionCatalog,
    current: &mut super::CurrentCharacteristics,
) {
    if !matches!(object.role, super::ObjectRole::Permanent(_)) {
        return;
    }
    let Some(faces) = room_faces(object, catalog) else {
        return;
    };
    let doors = designated(&object.designations);
    current.abilities.clear();
    current.colors = vizier_content_magic::ColorSet::default();
    current.keywords.clear();
    for (index, face) in faces.iter().enumerate() {
        let Some(face) = catalog.face(*face) else {
            continue;
        };
        let unlocked = doors.is_unlocked(if index == 0 {
            RoomDoor::Left
        } else {
            RoomDoor::Right
        });
        if unlocked {
            current.colors = vizier_content_magic::ColorSet::from_bits(
                current.colors.bits() | face.colors.bits(),
            )
            .expect("valid color union");
            current.keywords.extend_from_slice(&face.keywords);
        }
    }
    // The abilities of an unlocked door, both unlock abilities and each
    // ability that no half states.
    let locked = |id: &vizier_content_magic::AbilityDefId| {
        vizier_content_magic::room_unlock_selection(catalog, *id).is_none()
            && faces.iter().enumerate().any(|(index, face)| {
                let door = if index == 0 {
                    RoomDoor::Left
                } else {
                    RoomDoor::Right
                };
                !doors.is_unlocked(door)
                    && catalog
                        .face(*face)
                        .is_some_and(|face| face.abilities.contains(id))
            })
    };
    current.abilities.extend(
        ability_ids(catalog, &object.representation, faces)
            .into_iter()
            .filter(|id| !locked(id)),
    );
    // A keyword that an exception gave to a copy stays whatever the doors are.
    let copy = object
        .representation
        .card_like()
        .and_then(|card| card.copy.as_deref());
    if let Some(copy) = copy {
        let stated = |keyword: &&vizier_content_magic::KeywordAbilityId| {
            faces.iter().all(|face| {
                catalog
                    .face(*face)
                    .is_none_or(|face| !face.keywords.contains(keyword))
            })
        };
        current
            .keywords
            .extend(copy.copiable.keywords.iter().filter(stated).copied());
    }
    current.abilities.sort_unstable();
    current.abilities.dedup();
    current.keywords.sort_unstable();
    current.keywords.dedup();
}

#[cfg(test)]
#[path = "room_doors_tests.rs"]
pub(crate) mod tests;
