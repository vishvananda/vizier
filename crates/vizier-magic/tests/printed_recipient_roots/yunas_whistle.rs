use crate::knight::object_in;
use crate::reveal_trigger::{A, B, BEAR, CRAB, Reveal};
use vizier_magic_wire::Target;
use vizier_magic_wire::state::ZoneKind;

const SPELL: &str = "39bf633c-41a6-496d-8aef-1ab7befb503d";

#[test]
fn revealed_creature_in_hand_supplies_counters_to_a_friendly_target() {
    Reveal {
        source: include_str!("yunas_whistle.jsonl"),
        spell: SPELL,
        from: ZoneKind::Hand,
        land: "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6",
        cost: 3,
        revealed: CRAB,
        amount: 4,
    }
    .check(
        |game| {
            let bear = object_in(game, None, ZoneKind::Battlefield, BEAR);
            let pending = game.pending_target_decision().unwrap();
            assert_eq!(pending.groups[0].legal_targets, vec![Target::Object(bear)]);
            assert!(pending.choose_single(Target::Player(B)).is_none());
            object_in(game, Some(A), ZoneKind::Hand, CRAB);
            object_in(game, Some(A), ZoneKind::Graveyard, SPELL);
            assert_eq!(
                game.current_characteristics(bear)
                    .unwrap()
                    .power
                    .unwrap()
                    .get(),
                2
            );
            Target::Object(bear)
        },
        |game| {
            let bear = object_in(game, None, ZoneKind::Battlefield, BEAR);
            let stats = game.current_characteristics(bear).unwrap();
            assert_eq!(stats.power.unwrap().get(), 6);
            assert_eq!(stats.toughness.unwrap().get(), 6);
            object_in(game, Some(A), ZoneKind::Hand, CRAB);
        },
    );
}
