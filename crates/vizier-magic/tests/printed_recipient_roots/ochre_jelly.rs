//! A killed creature leaves counters only on its historical incarnation.
use crate::common::{issued, issued_payment};
use crate::departed_copy::{
    A, B, advance_to_end, check_name, check_wait, reject_forged_trigger, setup, tokens,
};
use crate::knight::{object_in, resolve, root};
use vizier_magic_wire::state::ZoneKind;
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, Target};

const CARDS: &str = include_str!("ochre_jelly.jsonl");
const JELLY: &str = "2b757d32-09a3-49cd-ada4-84b5335178ce";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";

fn kill(counters: u32) -> MagicEngine {
    let (mut game, mut id) = setup(
        CARDS,
        MOUNTAIN,
        vec![
            (JELLY, B, ZoneKind::Battlefield, counters),
            (BOLT, A, ZoneKind::Hand, 0),
            (MOUNTAIN, A, ZoneKind::Battlefield, 0),
        ],
    );
    for viewer in [A, B] {
        root(&game, viewer).expect("initial root");
    }
    let object = object_in(&game, Some(A), ZoneKind::Hand, BOLT);
    let jelly = object_in(&game, None, ZoneKind::Battlefield, JELLY);
    let outcome = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    let MagicOutcome::Suspended(targets) = outcome else {
        panic!("target choice")
    };
    let command = targets.choose_single(Target::Object(jelly)).unwrap();
    let result = issued(&mut game, &mut id, A, &command);
    let MagicOutcome::SuspendedPayment(payment) = result else {
        panic!("spell payment")
    };
    let pending = game.pending_command_id().unwrap();
    let paid = issued_payment(&mut game, &payment, pending);
    assert!(matches!(&paid, MagicOutcome::Committed(_)));
    id = pending.0 + 1;
    resolve(&mut game, &mut id);
    object_in(&game, Some(B), ZoneKind::Graveyard, JELLY);
    assert_eq!(game.audit_delayed_trigger_effects().count(), 0);
    game
}

#[test]
fn even_and_odd_death_counts_use_one_historical_object() {
    for counters in [2, 3] {
        let game = kill(counters);
        for viewer in [A, B] {
            reject_forged_trigger(&game, viewer);
            let mut observed = root(&game, viewer).expect("death trigger");
            let mut id = 300;
            resolve(&mut observed, &mut id);
            check_wait(&observed, A, |after, token| {
                check_name(after, token, "Ochre Jelly", B);
                let stats = after.current_characteristics(token).unwrap();
                assert_eq!(stats.power.unwrap().get(), 1);
                assert_eq!(stats.toughness.unwrap().get(), 1);
            });
        }
    }
}

#[test]
fn a_single_counter_never_creates_a_death_trigger() {
    let game = kill(1);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).expect("ordinary priority");
        let mut id = 400;
        advance_to_end(&mut copy, &mut id, A);
        assert_eq!(copy.audit_delayed_trigger_effects().count(), 0);
        assert!(tokens(&copy).is_empty());
        assert!(copy.state().objects().iter().all(|(_, object)| {
            !matches!(
                object.role,
                vizier_magic_wire::state::ObjectRole::StackAbility(_)
            )
        }));
    }
}
