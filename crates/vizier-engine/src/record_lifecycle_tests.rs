use super::*;
use crate::{
    ids::RegionId,
    record::{ExtensionRecord, RecordStatus},
    region::ObjectLocation,
    transition::{TransitionObject, ZonePosition},
};

type Record =
    ExtensionRecord<usize, GameInstanceId, Option<bool>, Option<ObjectId>, Reference, u64>;
#[derive(Debug, Clone, PartialEq, Eq)]
enum Reference {
    Live(ObjectId),
    Past(u64),
}
#[derive(Clone)]
struct Successor(TransitionObject);
impl ZoneSuccessor for Successor {
    fn destination(&self) -> TransitionObject {
        self.0
    }
    fn set_position(&mut self, position: ZonePosition) {
        self.0.location = position.location;
    }
}
struct Movement {
    source: TransitionObject,
    successors: Vec<Successor>,
    observed: u64,
}
impl ZoneTransition for Movement {
    type Successor = Successor;
    fn source(&self) -> TransitionObject {
        self.source
    }
    fn successors(&self) -> &[Successor] {
        &self.successors
    }
    fn successors_mut(&mut self) -> &mut [Successor] {
        &mut self.successors
    }
}
fn object(n: u32) -> ObjectId {
    ObjectId::from_parts(n, 1)
}
fn game(n: u32) -> GameInstanceId {
    GameInstanceId::from_index(n)
}
fn location(n: u32, scope: u32) -> TransitionObject {
    TransitionObject {
        object: object(n),
        game: game(scope),
        location: ObjectLocation {
            region: RegionId::from_index(0),
            container: None,
        },
    }
}
fn movement(source: u32, successors: &[(u32, u32)]) -> Movement {
    Movement {
        source: location(source, 0),
        successors: successors
            .iter()
            .map(|&(id, scope)| Successor(location(id, scope)))
            .collect(),
        observed: u64::from(source) + 10,
    }
}
fn record(id: usize, owner: Option<ObjectId>) -> Record {
    Record {
        id,
        game: game(0),
        schema: Some(true),
        owner,
        fields: vec![],
        status: RecordStatus::Live,
    }
}
struct Rules;
impl ZoneRecordRules for Rules {
    type Record = Record;
    type Transition = Movement;
    type Error = &'static str;
    fn origin(&self, record: &Record) -> Origin {
        Origin {
            object: record.owner,
            game: record.game,
            live: record.status == RecordStatus::Live,
        }
    }
    fn rebind_values(&self, record: &mut Record, movement: &Movement) {
        for value in record.fields.iter_mut().flatten() {
            if *value == Reference::Live(movement.source.object) {
                *value = Reference::Past(movement.observed);
            }
        }
    }
    fn follows(&self, record: &Record) -> Result<bool, Self::Error> {
        record.schema.ok_or("unknown schema")
    }
    fn migrate_owner(&self, record: &mut Record, successor: Option<ObjectId>, movement: &Movement) {
        if let Some(next) = successor {
            record.owner = Some(next);
        } else {
            record.status = RecordStatus::Tombstone {
                removed_at: movement.observed,
            };
        }
    }
}

#[test]
fn ownership_follows_only_one_same_game_successor_when_the_schema_allows() {
    for (successors, follows, retained) in [
        (vec![(2, 0)], true, true),
        (vec![], true, false),
        (vec![(2, 0), (3, 0)], true, false),
        (vec![(2, 1)], true, false),
        (vec![(2, 0)], false, false),
    ] {
        let mut before = record(7, Some(object(1)));
        before.schema = Some(follows);
        let changes = plan(&Rules, [(7, &before)], &[movement(1, &successors)]).unwrap();
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].before, before);
        assert_eq!(changes[0].record, 7);
        if retained {
            assert_eq!(changes[0].after.owner, Some(object(2)));
            assert_eq!(changes[0].after.status, RecordStatus::Live);
        } else {
            assert_eq!(changes[0].after.owner, before.owner);
            assert_eq!(
                changes[0].after.status,
                RecordStatus::Tombstone { removed_at: 11 }
            );
        }
    }
}

#[test]
fn references_migrate_in_tombstones_and_unrelated_owners_without_retention_lookups() {
    let mut records = vec![record(3, None), record(9, Some(object(1))), record(5, None)];
    records[0].fields = vec![
        Some(Reference::Live(object(2))),
        None,
        Some(Reference::Live(object(1))),
    ];
    records[0].schema = None;
    records[1].fields = vec![Some(Reference::Live(object(1)))];
    records[1].schema = None;
    records[1].status = RecordStatus::Tombstone { removed_at: 4 };
    let original = records.clone();
    let changes = plan(
        &Rules,
        records.iter().map(|r| (r.id, r)),
        &[movement(1, &[]), movement(2, &[])],
    )
    .unwrap();
    assert_eq!(records, original);
    assert_eq!(
        changes
            .iter()
            .map(|change| change.record)
            .collect::<Vec<_>>(),
        [3, 9]
    );
    assert_eq!(
        changes[0].after.fields,
        [Some(Reference::Past(12)), None, Some(Reference::Past(11))]
    );
    assert_eq!(changes[1].after.fields, [Some(Reference::Past(11))]);
    assert_eq!(changes[1].after.status, records[1].status);
}

#[test]
fn simultaneous_departures_use_original_ownership_and_fail_without_partial_changes() {
    let records = vec![record(0, Some(object(1))), record(1, Some(object(2)))];
    let moves = [movement(1, &[(2, 0)]), movement(2, &[(3, 0)])];
    let changes = plan(&Rules, records.iter().map(|r| (r.id, r)), &moves).unwrap();
    assert_eq!(changes[0].after.owner, Some(object(2)));
    assert_eq!(changes[1].after.owner, Some(object(3)));
    let mut invalid = records;
    invalid[1].schema = None;
    let before = invalid.clone();
    assert_eq!(
        plan(&Rules, invalid.iter().map(|r| (r.id, r)), &moves),
        Err("unknown schema")
    );
    assert_eq!(invalid, before);
}
