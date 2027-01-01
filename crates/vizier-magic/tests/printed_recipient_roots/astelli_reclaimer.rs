use crate::entry_target_payment::{
    A, B, BEAR, INGOT, PLAINS, RELIC, WASTES, capture, cast, choose, setup, target_roots,
};
use crate::knight::{object_in, resolve, root};
use vizier_magic_wire::state::ZoneKind::{Battlefield, Graveyard, Hand};

const SOURCE: &str = include_str!("astelli_reclaimer.jsonl");
const RECLAIMER: &str = "bb956492-e3ed-483a-9169-5b795a8e619e";
const LOTUS: &str = "9a02a9a7-39d9-4763-85d3-747a0540b60b";
const DYNAMO: &str = "a699c663-8131-4045-9265-a83e86609374";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

#[test]
fn normal_and_warp_payments_bound_the_controller_graveyard_in_both_roots() {
    for (mode, amount, legal) in [
        (1, 5_i64, vec![LOTUS, INGOT, DYNAMO, RELIC]),
        (2, 3_i64, vec![INGOT, RELIC]),
    ] {
        let mut rows = vec![
            (RECLAIMER, A, Hand),
            (PLAINS, A, Battlefield),
            (WASTES, A, Battlefield),
            (WASTES, A, Battlefield),
            (LOTUS, A, Graveyard),
            (DYNAMO, A, Graveyard),
            (INGOT, A, Graveyard),
            (RELIC, A, Graveyard),
            (BOLT, A, Graveyard),
            (BEAR, A, Graveyard),
            (MOUNTAIN, A, Graveyard),
            (RELIC, B, Graveyard),
        ];
        let mut excluded = vec![
            (Some(A), BEAR),
            (Some(A), MOUNTAIN),
            (Some(A), BOLT),
            (Some(B), RELIC),
        ];
        if mode == 1 {
            rows.extend([(PLAINS, A, Battlefield), (WASTES, A, Battlefield)]);
        } else {
            excluded.extend([(Some(A), DYNAMO), (Some(A), LOTUS)]);
        }
        let (mut game, mut id) = setup(SOURCE, &rows);
        cast(&mut game, &mut id, RECLAIMER, Some(mode));
        let copy = target_roots(&game, Graveyard, legal[0]);
        for mut position in [copy, game] {
            let mut id = choose(&mut position, Graveyard, &legal, &excluded);
            capture(&position, amount, -1);
            for viewer in [A, B] {
                let mut restored = root(&position, viewer).expect("announced entry");
                let mut next = id;
                resolve(&mut restored, &mut next);
                object_in(&restored, None, Battlefield, legal[0]);
                object_in(&restored, Some(A), Graveyard, DYNAMO);
                object_in(&restored, Some(B), Graveyard, RELIC);
            }
            resolve(&mut position, &mut id);
            for viewer in [A, B] {
                let after = root(&position, viewer).expect("returned permanent");
                object_in(&after, None, Battlefield, RECLAIMER);
                object_in(&after, None, Battlefield, legal[0]);
                object_in(&after, Some(A), Graveyard, BEAR);
            }
        }
    }
}

#[test]
fn later_exile_cast_uses_a_new_payment() {
    use crate::common::advance_quietly;
    use crate::entry_target_payment::cast_object;
    use vizier_magic_wire::MagicOutcome;
    use vizier_magic_wire::state::{PhaseKind, StepKind, ZoneKind::Exile};
    let (mut game, mut id) = setup(
        SOURCE,
        &[
            (RECLAIMER, A, Hand),
            (PLAINS, A, Battlefield),
            (PLAINS, A, Battlefield),
            (WASTES, A, Battlefield),
            (WASTES, A, Battlefield),
            (WASTES, A, Battlefield),
            (RELIC, A, Graveyard),
            (INGOT, A, Graveyard),
            (LOTUS, A, Graveyard),
            (BEAR, A, Graveyard),
        ],
    );
    cast(&mut game, &mut id, RECLAIMER, Some(2));
    id = choose(&mut game, Graveyard, &[RELIC, INGOT], &[(Some(A), LOTUS)]);
    resolve(&mut game, &mut id);
    while game.state().active_flow_context().unwrap().flow().turn.step != Some(StepKind::End) {
        assert!(matches!(
            advance_quietly(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).expect("warp trigger");
        let mut next = id;
        resolve(&mut copy, &mut next);
        object_in(&copy, None, Exile, RECLAIMER);
    }
    resolve(&mut game, &mut id);
    for viewer in [A, B] {
        let copy = root(&game, viewer).expect("warp permission");
        object_in(&copy, None, Exile, RECLAIMER);
    }
    loop {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.normal_turn_player == A
            && turn.phase == PhaseKind::PrecombatMain
            && turn.step.is_none()
        {
            break;
        }
        assert!(matches!(
            advance_quietly(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    let mut copy = root(&game, A).expect("recast permission on a later turn");
    let exiled = object_in(&copy, None, Exile, RECLAIMER);
    cast_object(&mut copy, &mut id, exiled, None);
    id = choose(&mut copy, Graveyard, &[LOTUS, INGOT], &[(Some(A), BEAR)]);
    capture(&copy, 5, -1);
    resolve(&mut copy, &mut id);
    object_in(&copy, None, Battlefield, LOTUS);
    object_in(&copy, None, Battlefield, RECLAIMER);
}
