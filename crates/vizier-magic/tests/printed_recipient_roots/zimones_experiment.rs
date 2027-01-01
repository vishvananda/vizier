//! A creature land moves with lands, then no longer occupies the library.
use crate::common::region;
use crate::knight::object_in;
use crate::observed_selection::{A, BEAR, Case, MEMNITE, SHOCK};
use vizier_magic_wire::state::{ObjectRole, ZoneKind};

const ARBOR: &str = "e996cd67-739c-40f4-b276-0042acf26c71";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const CASE: Case = Case {
    source: include_str!("zimones_experiment.jsonl"),
    spell: "5faa9e54-1cc4-48c0-bbfa-a495087c36d6",
    mana: 4,
    gain: None,
    window: &[MOUNTAIN, MEMNITE, SHOCK, BEAR, ARBOR],
    cap: 2,
};

#[test]
fn revealed_creature_land_enters_only_once() {
    CASE.exercise(&[BEAR, ARBOR], |game| {
        let bear = object_in(game, Some(A), ZoneKind::Hand, BEAR);
        assert_eq!(region(game, A, ZoneKind::Hand), vec![bear]);
        let arbor = object_in(game, None, ZoneKind::Battlefield, ARBOR);
        let flow = game.state().active_flow_context().unwrap();
        let permanent = flow.objects().find(|(id, _)| *id == arbor).unwrap().1;
        assert!(matches!(&permanent.role, ObjectRole::Permanent(state) if state.tapped && state.base_controller == A));
    });
}
