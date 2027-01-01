use crate::multikicker_targets::{B, BEAR, CRAB, THOPTER, permanent, prove};
use vizier_magic_wire::Target;
use vizier_magic_wire::state::ObjectRole;

#[test]
fn comet_announces_two_kicks_and_deals_one_to_each_mixed_target() {
    prove(
        include_str!("comet_storm.jsonl"),
        "9c2b262b-53c0-41a1-8f1a-0c336453d4bf",
        "a3fb7228-e76b-4e96-a40e-20b5fed75685",
        |game| {
            vec![vec![
                Target::Player(B),
                Target::Object(permanent(game, BEAR)),
                Target::Object(permanent(game, CRAB)),
            ]]
        },
        |game| {
            let flow = game.state().active_flow_context().unwrap();
            assert_eq!(flow.instance().players.get(&B).unwrap().life.get(), 19);
            for (oracle, damage) in [(BEAR, 1), (CRAB, 1), (THOPTER, 0)] {
                let target = permanent(game, oracle);
                let (_, state) = flow.objects().find(|(id, _)| *id == target).unwrap();
                let ObjectRole::Permanent(creature) = &state.role else {
                    panic!("expected a permanent");
                };
                assert_eq!(creature.damage.marked.get(), damage);
            }
        },
    );
}
