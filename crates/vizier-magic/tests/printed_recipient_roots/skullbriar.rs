//! Counters follow a new incarnation only when the old one had the rule.
use crate::carried::{A, B, ISLAND, MOUNTAIN, SWAMP, cast_target, setup};
use crate::knight::{object_in, root, root_with_graph, tap_mana};
use vizier_content_magic::CounterKind;
use vizier_magic_wire::state::ZoneKind;
use vizier_magic_wire::{MagicEngine, counter_kind_id};

const SOURCE: &str = include_str!("skullbriar.jsonl");
const SKULL: &str = "088ac883-6f44-4046-bf19-81c7fd952e55";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const REANIMATE: &str = "a044474a-cd72-4e9d-bd8d-a08f2de9cdc0";
const SWORDS: &str = "b1544f21-7e98-461b-aed5-e748b0168c52";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const BOUNCE: &str = "837182db-1bf3-4a2c-bd01-1af9d9873561";
const EBB: &str = "30cc8f7b-3c28-40f5-8f8f-157e8212280b";
const FROG: &str = "74c4c1e2-c50d-4c8f-889a-0d5674dc6d67";

fn check(game: &MagicEngine, zone: ZoneKind, count: i64) {
    let owner = matches!(
        zone,
        ZoneKind::Graveyard | ZoneKind::Hand | ZoneKind::Library
    )
    .then_some(A);
    let object = object_in(game, owner, zone, SKULL);
    let context = game.state().active_flow_context().unwrap();
    let (_, state) = context.objects().find(|(id, _)| *id == object).unwrap();
    let bag = &state.counters;
    assert_eq!(bag.len(), usize::from(count > 0));
    if count > 0 {
        assert_eq!(
            bag[&counter_kind_id(CounterKind::PlusOnePlusOne)].get(),
            count
        );
    }
    let current = game.current_characteristics(object).unwrap();
    assert_eq!(current.power.unwrap().get(), count + 1);
    assert_eq!(current.toughness.unwrap().get(), count + 1);
}

#[test]
fn graveyard_roots_reanimate_the_new_incarnation() {
    let (mut game, mut id) = setup(
        SOURCE,
        &[
            (SKULL, ZoneKind::Battlefield, 2),
            (MOUNTAIN, ZoneKind::Battlefield, 0),
            (SWAMP, ZoneKind::Battlefield, 0),
            (BOLT, ZoneKind::Hand, 0),
            (REANIMATE, ZoneKind::Hand, 0),
        ],
    );
    for viewer in [A, B] {
        check(&root(&game, viewer).unwrap(), ZoneKind::Battlefield, 2);
    }
    let old = object_in(&game, None, ZoneKind::Battlefield, SKULL);
    tap_mana(&mut game, &mut id, A, MOUNTAIN, 1);
    cast_target(&mut game, &mut id, BOLT, old);
    assert!(
        game.state()
            .active_flow_context()
            .unwrap()
            .objects()
            .all(|(id, _)| id != old)
    );
    check(&game, ZoneKind::Graveyard, 2);
    for viewer in [A, B] {
        let mut independent = root(&game, viewer).unwrap();
        check(&independent, ZoneKind::Graveyard, 2);
        assert!(
            root_with_graph(&game, viewer, |graph| {
                let card = graph
                    .zones
                    .iter_mut()
                    .flat_map(|zone| &mut zone.cards)
                    .find(|card| !card.counters.is_empty())
                    .unwrap();
                card.counters
                    .insert(counter_kind_id(CounterKind::Vigilance), 1.into());
            })
            .is_err()
        );
        let card = object_in(&independent, Some(A), ZoneKind::Graveyard, SKULL);
        let mut local = 100;
        tap_mana(&mut independent, &mut local, A, SWAMP, 1);
        cast_target(&mut independent, &mut local, REANIMATE, card);
        check(&independent, ZoneKind::Battlefield, 2);
    }
}

#[test]
fn final_destination_and_ability_loss_control_retention() {
    for (spell, land, mana, destination, expected) in [
        (SWORDS, PLAINS, 1, ZoneKind::Exile, 2),
        (BOUNCE, ISLAND, 1, ZoneKind::Hand, 0),
        (EBB, ISLAND, 3, ZoneKind::Library, 0),
        (FROG, ISLAND, 2, ZoneKind::Graveyard, 0),
    ] {
        let mut rows = vec![
            (SKULL, ZoneKind::Battlefield, 2),
            (spell, ZoneKind::Hand, 0),
        ];
        rows.extend(std::iter::repeat_n((land, ZoneKind::Battlefield, 0), mana));
        if spell == FROG {
            rows.extend([
                (BOLT, ZoneKind::Hand, 0),
                (MOUNTAIN, ZoneKind::Battlefield, 0),
            ]);
        }
        let (mut game, mut id) = setup(SOURCE, &rows);
        let object = object_in(&game, None, ZoneKind::Battlefield, SKULL);
        tap_mana(&mut game, &mut id, A, land, mana);
        cast_target(&mut game, &mut id, spell, object);
        if spell == FROG {
            tap_mana(&mut game, &mut id, A, MOUNTAIN, 1);
            cast_target(&mut game, &mut id, BOLT, object);
        }
        check(&game, destination, expected);
        for viewer in [A, B] {
            check(&root(&game, viewer).unwrap(), destination, expected);
        }
    }
}
