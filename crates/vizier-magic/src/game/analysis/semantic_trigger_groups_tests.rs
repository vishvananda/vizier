use super::{Color, SemanticTriggerCapture, SimulationError, TypedValue, native, recipient};
use crate::state::ObjectReference;
use crate::{CardPack, SemanticObjectReference, SemanticSnapshotHandle};
use vizier_content_magic::AbilityDefId;
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::MAXIMUM_BOUNDED_ITEMS;

const SOURCE: &str =
    include_str!("../../../tests/printed_recipient_roots/large_arrival_groups.jsonl");

fn fixture() -> (CardPack, [AbilityDefId; 2], AbilityDefId) {
    let pack = CardPack::from_json_lines(SOURCE).unwrap();
    let producer = |name| pack.abilities(pack.id_for_name(name).unwrap())[0].id;
    let source = producer("Mysterio, Master of Illusion");
    let arrival = producer("Ghostway");
    let groups = [source, arrival].map(|id| pack.catalog().linked_ability_pair(id).unwrap());
    (pack, groups, source)
}

fn objects(count: u16) -> (Vec<TypedValue>, Vec<SemanticTriggerCapture>) {
    (1..=count)
        .map(|i| {
            (
                TypedValue::Object(ObjectReference::Live(ObjectId::from_parts(u32::from(i), 1))),
                SemanticTriggerCapture::Object(SemanticObjectReference::Snapshot(
                    SemanticSnapshotHandle(u64::from(i)),
                )),
            )
        })
        .unzip()
}

#[test]
fn both_group_producers_admit_65_and_the_bound_but_no_more() {
    let (pack, groups, ordinary) = fixture();
    let catalog = pack.catalog();
    for count in [65, MAXIMUM_BOUNDED_ITEMS] {
        let (local, graph) = objects(count);
        for child in groups {
            native(catalog, child, &local).unwrap();
            recipient(catalog, child, &graph, &[]).unwrap();
            assert!(crate::game::trigger_capture_schema::valid(
                catalog.ability(child).unwrap(),
                catalog,
                &local,
            ));
        }
        assert!(matches!(
            native(catalog, ordinary, &local),
            Err(SimulationError::WorkBudget)
        ));
        assert!(matches!(
            recipient(catalog, ordinary, &graph, &[]),
            Err(SimulationError::WorkBudget)
        ));
        // The ordinary bound remains unchanged. Admission of the concrete
        // payload still requires the trigger's own schema.
        native(catalog, ordinary, &local[..64]).unwrap();
        recipient(catalog, ordinary, &graph[..64], &[]).unwrap();
    }
    let (local, graph) = objects(MAXIMUM_BOUNDED_ITEMS + 1);
    for child in groups {
        assert!(matches!(
            native(catalog, child, &local),
            Err(SimulationError::WorkBudget)
        ));
        assert!(matches!(
            recipient(catalog, child, &graph, &[]),
            Err(SimulationError::WorkBudget)
        ));
    }
}

#[test]
fn malformed_large_groups_fail_before_and_after_object_binding() {
    let (pack, groups, _) = fixture();
    let catalog = pack.catalog();
    for child in groups {
        let (mut local, mut graph) = objects(65);
        assert!(recipient(catalog, child, &graph, &[Color::Blue]).is_err());
        local[64] = local[0].clone();
        graph[64] = graph[0].clone();
        assert!(native(catalog, child, &local).is_err());
        assert!(recipient(catalog, child, &graph, &[]).is_err());
        local[64] = TypedValue::Player(PlayerId(1));
        graph[64] = SemanticTriggerCapture::Player(PlayerId(1));
        assert!(native(catalog, child, &local).is_err());
        assert!(recipient(catalog, child, &graph, &[]).is_err());
        graph[64] = SemanticTriggerCapture::UnusedObject;
        assert!(recipient(catalog, child, &graph, &[]).is_err());
    }
}
