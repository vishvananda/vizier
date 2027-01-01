use crate::knight::object_in;
use crate::reveal_trigger::{A, B, BEAR, CRAB, Reveal};
use vizier_magic_wire::Target;
use vizier_magic_wire::state::{ObjectRole, ZoneKind};

const SPELL: &str = "d9f5fc77-40df-4872-b633-6bf5a22a8831";

#[test]
fn flashback_exiles_the_spell_and_the_trigger_keeps_the_nonland_value() {
    Reveal {
        source: include_str!("calibrated_blast.jsonl"),
        spell: SPELL,
        from: ZoneKind::Graveyard,
        land: "a3fb7228-e76b-4e96-a40e-20b5fed75685",
        cost: 5,
        revealed: BEAR,
        amount: 2,
    }
    .check(
        |game| {
            let pending = game.pending_target_decision().unwrap();
            assert!(pending.choose_single(Target::Player(B)).is_some());
            assert!(pending.choose_single(Target::Player(A)).is_some());
            object_in(game, None, ZoneKind::Exile, SPELL);
            object_in(game, Some(A), ZoneKind::Library, BEAR);
            Target::Object(object_in(game, None, ZoneKind::Battlefield, CRAB))
        },
        |game| {
            let crab = object_in(game, None, ZoneKind::Battlefield, CRAB);
            let flow = game.state().active_flow_context().unwrap();
            let (_, object) = flow.objects().find(|(id, _)| *id == crab).unwrap();
            let ObjectRole::Permanent(permanent) = &object.role else {
                panic!("the creature survived");
            };
            assert_eq!(permanent.damage.marked.get(), 2);
            object_in(game, None, ZoneKind::Exile, SPELL);
            object_in(game, Some(A), ZoneKind::Library, BEAR);
        },
    );
}
