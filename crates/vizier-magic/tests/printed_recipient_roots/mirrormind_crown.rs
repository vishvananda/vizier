use crate::common::{advance_quietly, pass};
use crate::first_token::{A, B, BEAR, CRAB, CROWN, answer, attach, branches, create, game, tokens};
use crate::knight::root;
use vizier_magic_wire::MagicOutcome;
use vizier_magic_wire::state::PhaseKind;

const SOURCE: &str = include_str!("mirrormind_crown.jsonl");

#[test]
fn copies_the_equipped_creature_or_keeps_the_soldiers() {
    branches(SOURCE, CROWN, BEAR);
}

#[test]
fn earlier_creation_before_equip_and_a_later_turn() {
    let mut game = game(SOURCE, CROWN, false);
    let mut id = 100;
    assert!(matches!(
        create(&mut game, &mut id, A),
        MagicOutcome::Committed(_)
    ));
    attach(&mut game, &mut id, CROWN, BEAR);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        assert!(matches!(
            create(&mut copy, &mut 500, A),
            MagicOutcome::Committed(_)
        ));
        tokens(&copy, A, None, 4);
    }
    attach(&mut game, &mut id, CROWN, CRAB);
    assert!(matches!(
        create(&mut game, &mut id, A),
        MagicOutcome::Committed(_)
    ));
    tokens(&game, A, None, 4);
    for _ in 0..80 {
        let flow = game.state().active_flow_context().unwrap();
        if flow.flow().turn.normal_turn_player == B
            && flow.flow().turn.phase == PhaseKind::PrecombatMain
        {
            break;
        }
        assert!(matches!(
            advance_quietly(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    assert_eq!(
        game.state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .normal_turn_player,
        B
    );
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        create(&mut game, &mut id, A),
        MagicOutcome::SuspendedReplacement(_)
    ));
    assert!(matches!(
        answer(&mut game, Some(CROWN)),
        MagicOutcome::Committed(_)
    ));
    for viewer in [A, B] {
        let after = root(&game, viewer).unwrap();
        let copies = after
            .state()
            .active_flow_context()
            .unwrap()
            .objects()
            .filter(|(_, object)| {
                object.is_token()
                    && object
                        .representation
                        .card_like()
                        .is_some_and(|card| card.copy.is_some())
            })
            .map(|(id, _)| {
                after
                    .current_characteristics(id)
                    .unwrap()
                    .toughness
                    .unwrap()
                    .get()
            })
            .collect::<Vec<_>>();
        // Fortress Crab is 1/6.
        assert_eq!(copies, [6, 6]);
    }
}

#[test]
fn opponent_creation_does_not_use_the_controllers_event() {
    let mut game = game(SOURCE, CROWN, false);
    let mut id = 100;
    attach(&mut game, &mut id, CROWN, BEAR);
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        create(&mut game, &mut id, B),
        MagicOutcome::Committed(_)
    ));
    tokens(&game, B, None, 2);
    assert!(matches!(
        create(&mut game, &mut id, A),
        MagicOutcome::SuspendedReplacement(_)
    ));
    assert!(matches!(
        answer(&mut game, Some(CROWN)),
        MagicOutcome::Committed(_)
    ));
    tokens(&game, A, Some(BEAR), 2);
}
