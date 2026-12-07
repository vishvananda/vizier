//! Typed dungeon geometry. Room effects remain ordinary compiled abilities.
//!
//! Oracle's room names are flavor text (CR 309.4b); neither a name nor a
//! card's identity determines its arrows. The compiler must supply the printed
//! geometry separately from the Oracle text of each room's effect.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::{AbilityDefId, CardDefId};

/// A room identifier local to one dungeon definition, independent of its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DungeonRoomId(pub u16);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DungeonRoom {
    /// Printed room name; presentation only, never used to choose an exit.
    pub label: String,
    pub id: DungeonRoomId,
    pub ability: AbilityDefId,
    /// Outgoing printed arrows, in printed choice order.
    pub exits: Vec<DungeonRoomId>,
}

/// A validated, finite directed room graph with one entrance and one bottom.
///
/// The private fields prevent a runtime from advancing on unchecked geometry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DungeonDefinition {
    card: CardDefId,
    entrance: DungeonRoomId,
    bottom: DungeonRoomId,
    rooms: BTreeMap<DungeonRoomId, DungeonRoom>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DungeonGeometryError {
    Empty,
    TooManyRooms,
    DuplicateRoom(DungeonRoomId),
    UnknownEntrance(DungeonRoomId),
    UnknownBottom(DungeonRoomId),
    UnknownExit {
        from: DungeonRoomId,
        to: DungeonRoomId,
    },
    DuplicateExit {
        from: DungeonRoomId,
        to: DungeonRoomId,
    },
    BottomHasExit(DungeonRoomId),
    DeadEnd(DungeonRoomId),
    UnreachableRoom(DungeonRoomId),
    Cycle,
}

impl DungeonDefinition {
    /// Validate geometry before it is admitted to runtime content.
    ///
    /// Room numbers need not be consecutive or ordered from top to bottom.
    ///
    /// # Errors
    ///
    /// Rejects oversized graphs, missing or duplicate rooms, invalid arrows,
    /// unreachable rooms, cycles, and terminal rooms other than the bottom.
    pub fn new(
        card: CardDefId,
        entrance: DungeonRoomId,
        bottom: DungeonRoomId,
        rooms: Vec<DungeonRoom>,
    ) -> Result<Self, DungeonGeometryError> {
        if rooms.is_empty() {
            return Err(DungeonGeometryError::Empty);
        }
        if rooms.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) {
            return Err(DungeonGeometryError::TooManyRooms);
        }
        let mut by_id = BTreeMap::new();
        for room in rooms {
            let id = room.id;
            if by_id.insert(id, room).is_some() {
                return Err(DungeonGeometryError::DuplicateRoom(id));
            }
        }
        let definition = Self {
            card,
            entrance,
            bottom,
            rooms: by_id,
        };
        definition.validate_exits()?;
        definition.validate_reachability()?;
        definition.validate_acyclic()?;
        Ok(definition)
    }

    #[must_use]
    pub const fn card(&self) -> CardDefId {
        self.card
    }

    #[must_use]
    pub const fn entrance(&self) -> DungeonRoomId {
        self.entrance
    }

    #[must_use]
    pub const fn bottom(&self) -> DungeonRoomId {
        self.bottom
    }

    #[must_use]
    pub fn room(&self, id: DungeonRoomId) -> Option<&DungeonRoom> {
        self.rooms.get(&id)
    }

    pub fn rooms(&self) -> impl Iterator<Item = &DungeonRoom> {
        self.rooms.values()
    }

    fn validate_exits(&self) -> Result<(), DungeonGeometryError> {
        if !self.rooms.contains_key(&self.entrance) {
            return Err(DungeonGeometryError::UnknownEntrance(self.entrance));
        }
        if !self.rooms.contains_key(&self.bottom) {
            return Err(DungeonGeometryError::UnknownBottom(self.bottom));
        }
        for room in self.rooms.values() {
            if room.id == self.bottom && !room.exits.is_empty() {
                return Err(DungeonGeometryError::BottomHasExit(room.id));
            }
            if room.id != self.bottom && room.exits.is_empty() {
                return Err(DungeonGeometryError::DeadEnd(room.id));
            }
            let mut seen = BTreeSet::new();
            for to in &room.exits {
                if !self.rooms.contains_key(to) {
                    return Err(DungeonGeometryError::UnknownExit {
                        from: room.id,
                        to: *to,
                    });
                }
                if !seen.insert(*to) {
                    return Err(DungeonGeometryError::DuplicateExit {
                        from: room.id,
                        to: *to,
                    });
                }
            }
        }
        Ok(())
    }

    fn validate_reachability(&self) -> Result<(), DungeonGeometryError> {
        let mut reached = BTreeSet::new();
        let mut pending = vec![self.entrance];
        while let Some(id) = pending.pop() {
            if reached.insert(id) {
                pending.extend(self.rooms[&id].exits.iter().copied());
            }
        }
        if let Some(id) = self.rooms.keys().find(|id| !reached.contains(id)) {
            return Err(DungeonGeometryError::UnreachableRoom(*id));
        }
        Ok(())
    }

    fn validate_acyclic(&self) -> Result<(), DungeonGeometryError> {
        let mut incoming: BTreeMap<_, usize> = self.rooms.keys().map(|id| (*id, 0)).collect();
        for room in self.rooms.values() {
            for to in &room.exits {
                *incoming.get_mut(to).expect("validated exit") += 1;
            }
        }
        let mut ready: VecDeque<_> = incoming
            .iter()
            .filter_map(|(id, count)| (*count == 0).then_some(*id))
            .collect();
        let mut visited = 0;
        while let Some(id) = ready.pop_front() {
            visited += 1;
            for to in &self.rooms[&id].exits {
                let count = incoming.get_mut(to).expect("validated exit");
                *count -= 1;
                if *count == 0 {
                    ready.push_back(*to);
                }
            }
        }
        if visited != self.rooms.len() {
            return Err(DungeonGeometryError::Cycle);
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    fn room(id: u16, exits: &[u16]) -> DungeonRoom {
        DungeonRoom {
            label: format!("Room {id}"),
            id: DungeonRoomId(id),
            ability: AbilityDefId::from_index(u32::from(id)),
            exits: exits.iter().copied().map(DungeonRoomId).collect(),
        }
    }

    fn branches_and_merges_follow_printed_arrows_not_room_numbers() {
        let dungeon = DungeonDefinition::new(
            CardDefId::from_index(0),
            DungeonRoomId(90),
            DungeonRoomId(3),
            vec![
                room(90, &[42, 2]),
                room(2, &[3]),
                room(42, &[3]),
                room(3, &[]),
            ],
        )
        .unwrap();
        assert_eq!(dungeon.entrance(), DungeonRoomId(90));
        assert_eq!(dungeon.bottom(), DungeonRoomId(3));
        assert_eq!(
            dungeon.room(DungeonRoomId(90)).unwrap().exits,
            [DungeonRoomId(42), DungeonRoomId(2)]
        );
        assert_eq!(
            dungeon.room(DungeonRoomId(2)).unwrap().ability,
            AbilityDefId::from_index(2)
        );
        assert_eq!(dungeon.rooms().count(), 4);
        assert!(dungeon.room(DungeonRoomId(4)).is_none());
    }

    fn rejects_nonexistent_duplicate_and_backwards_cycle_arrows() {
        for (rooms, expected) in [
            (
                vec![room(0, &[2]), room(1, &[])],
                DungeonGeometryError::UnknownExit {
                    from: DungeonRoomId(0),
                    to: DungeonRoomId(2),
                },
            ),
            (
                vec![room(0, &[1, 1]), room(1, &[])],
                DungeonGeometryError::DuplicateExit {
                    from: DungeonRoomId(0),
                    to: DungeonRoomId(1),
                },
            ),
            (
                vec![room(0, &[2]), room(2, &[0, 1]), room(1, &[])],
                DungeonGeometryError::Cycle,
            ),
            (
                vec![room(0, &[1]), room(1, &[0])],
                DungeonGeometryError::BottomHasExit(DungeonRoomId(1)),
            ),
        ] {
            assert_eq!(
                DungeonDefinition::new(
                    CardDefId::from_index(0),
                    DungeonRoomId(0),
                    DungeonRoomId(1),
                    rooms
                ),
                Err(expected)
            );
        }
    }

    fn every_admitted_room_is_reachable_and_terminates_at_the_bottom() {
        for (rooms, expected) in [
            (
                vec![room(0, &[1]), room(1, &[]), room(2, &[])],
                DungeonGeometryError::DeadEnd(DungeonRoomId(2)),
            ),
            (
                vec![room(0, &[1]), room(1, &[]), room(2, &[1])],
                DungeonGeometryError::UnreachableRoom(DungeonRoomId(2)),
            ),
            (
                vec![room(0, &[2]), room(1, &[]), room(2, &[])],
                DungeonGeometryError::DeadEnd(DungeonRoomId(2)),
            ),
            (
                vec![room(0, &[1]), room(0, &[1]), room(1, &[])],
                DungeonGeometryError::DuplicateRoom(DungeonRoomId(0)),
            ),
        ] {
            assert_eq!(
                DungeonDefinition::new(
                    CardDefId::from_index(0),
                    DungeonRoomId(0),
                    DungeonRoomId(1),
                    rooms
                ),
                Err(expected)
            );
        }
    }

    fn empty_missing_endpoints_and_single_room_geometry() {
        let card = CardDefId::from_index(0);
        let room_id = DungeonRoomId(0);
        assert_eq!(
            DungeonDefinition::new(card, room_id, room_id, vec![]),
            Err(DungeonGeometryError::Empty)
        );
        assert_eq!(
            DungeonDefinition::new(card, DungeonRoomId(1), room_id, vec![room(0, &[])]),
            Err(DungeonGeometryError::UnknownEntrance(DungeonRoomId(1)))
        );
        assert_eq!(
            DungeonDefinition::new(card, room_id, DungeonRoomId(1), vec![room(0, &[])]),
            Err(DungeonGeometryError::UnknownBottom(DungeonRoomId(1)))
        );
        assert!(DungeonDefinition::new(card, room_id, room_id, vec![room(0, &[])]).is_ok());
        let oversized = (0..=vizier_rules::MAXIMUM_BOUNDED_ITEMS)
            .map(|id| room(id, &[]))
            .collect();
        assert_eq!(
            DungeonDefinition::new(card, room_id, room_id, oversized),
            Err(DungeonGeometryError::TooManyRooms)
        );
    }

    pub(crate) fn assert_dungeon_contract() {
        branches_and_merges_follow_printed_arrows_not_room_numbers();
        rejects_nonexistent_duplicate_and_backwards_cycle_arrows();
        every_admitted_room_is_reachable_and_terminates_at_the_bottom();
        empty_missing_endpoints_and_single_room_geometry();
    }
}

pub(crate) mod catalog {
    //! Catalog admission and semantic hashing for printed dungeon diagrams.
    use crate::{
        AbilityKind, AbilityOwner, AbilityZone, CatalogError, DefinitionCatalog,
        TriggerControllerScope, TriggerEventKind, TriggerSubject,
    };
    use vizier_core::CanonicalHasher;

    pub(crate) fn validate(catalog: &DefinitionCatalog) -> Result<(), CatalogError> {
        for (card, dungeon) in &catalog.dungeons {
            if *card != dungeon.card() {
                return Err(CatalogError::InvalidReference);
            }
            let definition = catalog.card(*card).ok_or(CatalogError::InvalidReference)?;
            let face = catalog
                .face(definition.default_face)
                .ok_or(CatalogError::InvalidReference)?;
            if face.type_line.card_types.len() != 1
                || catalog
                    .registries
                    .card_types
                    .get(face.type_line.card_types[0])
                    .map(|entry| entry.external_id.as_str())
                    != Some("Dungeon")
            {
                return Err(CatalogError::InvalidReference);
            }
            let mut abilities = std::collections::BTreeSet::new();
            for room in dungeon.rooms() {
                let ability = catalog
                    .ability(room.ability)
                    .ok_or(CatalogError::InvalidReference)?;
                if ability.owner != AbilityOwner::Face(face.id)
                    || !face.abilities.contains(&room.ability)
                    || !abilities.insert(room.ability)
                    || ability.kind != AbilityKind::Triggered
                    || ability.active_zones.zones != [AbilityZone::Command]
                    || ability.trigger.as_ref().is_none_or(|trigger| {
                        trigger.event != TriggerEventKind::DungeonRoomEntered(room.id)
                            || trigger.controller_scope != TriggerControllerScope::SourceController
                            || trigger.subject != TriggerSubject::Source
                    })
                {
                    return Err(CatalogError::InvalidReference);
                }
            }
            if abilities.len() != face.abilities.len() {
                return Err(CatalogError::InvalidReference);
            }
        }
        for ability in &catalog.abilities {
            if let Some(TriggerEventKind::DungeonRoomEntered(room)) =
                ability.trigger.as_ref().map(|trigger| trigger.event)
            {
                let AbilityOwner::Face(face) = ability.owner else {
                    return Err(CatalogError::InvalidReference);
                };
                let card = catalog
                    .face(face)
                    .ok_or(CatalogError::InvalidReference)?
                    .card;
                if catalog.dungeons.get(&card).is_none_or(|dungeon| {
                    dungeon
                        .rooms()
                        .all(|entry| entry.id != room || entry.ability != ability.id)
                }) {
                    return Err(CatalogError::InvalidReference);
                }
            }
        }
        Ok(())
    }

    pub(crate) fn hash(hash: &mut CanonicalHasher, catalog: &DefinitionCatalog) {
        // Retain established identities for catalogs without dungeon diagrams.
        if catalog.dungeons.is_empty() {
            return;
        }
        hash.bytes(b"dungeon-diagrams-v1");
        hash.u64(catalog.dungeons.len() as u64);
        for dungeon in catalog.dungeons.values() {
            hash.u32(dungeon.card().index());
            hash.u32(u32::from(dungeon.entrance().0));
            hash.u32(u32::from(dungeon.bottom().0));
            hash.u64(dungeon.rooms().count() as u64);
            for room in dungeon.rooms() {
                hash.bytes(room.label.as_bytes());
                hash.u32(u32::from(room.id.0));
                hash.u32(room.ability.index());
                hash.u64(room.exits.len() as u64);
                for exit in &room.exits {
                    hash.u32(u32::from(exit.0));
                }
            }
        }
    }
}
