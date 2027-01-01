use crate::spell_observers::{A, B, MEMNITE, cast, check_actor, fixture, life};
use crate::{common, knight};
use vizier_magic_wire::state::ZoneKind::{Battlefield, Hand};
use vizier_magic_wire::{MagicEngine, MagicOutcome, Target};

const SOURCE: &str = include_str!("curse_of_shaken_faith.jsonl");
const CURSE: &str = "297494f0-1f79-4f77-b68b-6ed858e21f4e";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const WEATHER: &str = "3a091f7b-efc9-4aaa-9da8-157ef8099a36";

fn enchant_opponent() -> (MagicEngine, u64) {
    let (mut game, mut id) = fixture(
        SOURCE,
        &[
            (CURSE, A, Hand),
            (MOUNTAIN, A, Battlefield),
            (MOUNTAIN, A, Battlefield),
            (MEMNITE, A, Hand),
            (SHOCK, B, Hand),
            (SHOCK, B, Hand),
            (WEATHER, B, Hand),
            (MOUNTAIN, B, Battlefield),
            (MOUNTAIN, B, Battlefield),
            (FOREST, B, Battlefield),
        ],
    );
    knight::tap_mana(&mut game, &mut id, A, MOUNTAIN, 2);
    cast(&mut game, &mut id, A, CURSE, Some(Target::Player(B)));
    knight::resolve(&mut game, &mut id);
    (game, id)
}

fn yield_to_opponent(game: &mut MagicEngine, id: &mut u64) {
    let outcome = common::pass(game, id);
    assert!(matches!(&outcome, MagicOutcome::Committed(_)));
}

#[test]
fn only_the_enchanted_players_later_cast_deals_damage() {
    let (mut game, mut id) = enchant_opponent();
    cast(&mut game, &mut id, A, MEMNITE, None);
    knight::resolve(&mut game, &mut id);
    yield_to_opponent(&mut game, &mut id);
    cast(&mut game, &mut id, B, SHOCK, Some(Target::Player(A)));
    knight::resolve(&mut game, &mut id);
    assert_eq!(life(&game), [18, 20]);

    for viewer in [A, B] {
        let mut local = knight::root(&game, viewer).unwrap();
        let mut next = 100;
        yield_to_opponent(&mut local, &mut next);
        cast(&mut local, &mut next, B, SHOCK, Some(Target::Player(A)));
        knight::resolve(&mut local, &mut next);
        assert_eq!(life(&local), [18, 18]);
    }
    yield_to_opponent(&mut game, &mut id);
    cast(&mut game, &mut id, B, SHOCK, Some(Target::Player(A)));
    check_actor(&game, B, [18, 18]);
    knight::resolve(&mut game, &mut id);
    knight::resolve(&mut game, &mut id);
    assert_eq!(life(&game), [16, 18]);
}

#[test]
fn first_spell_is_exempt_but_its_storm_copy_is_observed() {
    let (mut game, mut id) = enchant_opponent();
    yield_to_opponent(&mut game, &mut id);
    // The Aura itself supplies the one earlier spell for storm.
    for viewer in [A, B] {
        let mut local = knight::root(&game, viewer).unwrap();
        let mut next = 200;
        cast(&mut local, &mut next, B, WEATHER, None);
        knight::resolve(&mut local, &mut next);
        knight::resolve(&mut local, &mut next);
        assert_eq!(life(&local), [20, 18]);
    }
    cast(&mut game, &mut id, B, WEATHER, None);
    knight::resolve(&mut game, &mut id);
    assert_eq!(life(&game), [20, 20]);
    check_actor(&game, B, [20, 18]);
    for _ in 0..3 {
        knight::resolve(&mut game, &mut id);
    }
    assert_eq!(life(&game), [20, 24]);
}

#[test]
fn only_the_enchanted_seat_counts_its_own_spells() {
    use crate::spell_observers::{RUBY, THIRD, multiplayer, next_main, resolve_three};

    let mut game = multiplayer(SOURCE, [&[RUBY, RUBY, CURSE], &[MEMNITE; 3], &[MEMNITE; 3]]);
    let mut id = 1;
    for _ in 0..2 {
        cast(&mut game, &mut id, A, RUBY, None);
        resolve_three(&mut game, &mut id);
    }
    knight::tap_mana(&mut game, &mut id, A, RUBY, 2);
    cast(&mut game, &mut id, A, CURSE, Some(Target::Player(THIRD)));
    resolve_three(&mut game, &mut id);
    for player in [B, THIRD] {
        next_main(&mut game, &mut id, player);
        for _ in 0..2 {
            cast(&mut game, &mut id, player, MEMNITE, None);
            resolve_three(&mut game, &mut id);
        }
    }
    assert_eq!(life(&game), [20, 20]);
    assert_eq!(
        game.state().active_instance().players[&THIRD].life.get(),
        18
    );
    resolve_three(&mut game, &mut id);
    assert_eq!(
        game.state().active_instance().players[&THIRD].life.get(),
        18
    );
}

#[test]
fn aura_target_and_payment_keep_the_casting_players_authority() {
    use vizier_magic_wire::{MagicCommand, SimulationError};

    let (mut game, mut id) = fixture(
        SOURCE,
        &[
            (CURSE, A, Hand),
            (MEMNITE, A, Hand),
            (MEMNITE, B, Battlefield),
            (MOUNTAIN, A, Battlefield),
            (MOUNTAIN, A, Battlefield),
        ],
    );
    knight::tap_mana(&mut game, &mut id, A, MOUNTAIN, 2);
    let object = knight::object_in(&game, Some(A), Hand, CURSE);
    let outcome = common::issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    assert!(matches!(&outcome, MagicOutcome::Suspended(_)));
    match knight::root(&game, B) {
        Ok(waiting) => {
            if let Some(decision) = waiting.pending_target_decision() {
                assert_eq!(decision.authority, A);
            }
        }
        Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("unexpected targeting boundary: {error:?}"),
    }
    let mut local = knight::root(&game, A).unwrap();
    let host = knight::object_in(&local, None, Battlefield, MEMNITE);
    let choice = local.pending_target_decision().unwrap();
    assert_eq!(choice.authority, A);
    assert!(choice.choose_single(Target::Object(host)).is_none());
    let select = choice.choose_single(Target::Player(A)).unwrap();
    let mut next = local.pending_command_id().unwrap().0;
    let outcome = common::issued(&mut local, &mut next, A, &select);
    if matches!(&outcome, MagicOutcome::SuspendedPayment(_)) {
        match knight::root(&local, B) {
            Ok(waiting) => {
                if let Some(payment) = waiting.pending_payment() {
                    assert_eq!(payment.player, A);
                }
            }
            Err(SimulationError::IncompleteKnowledge) => {}
            Err(error) => panic!("unexpected payment boundary: {error:?}"),
        }
        local = knight::root(&local, A).unwrap();
        let payment = local.pending_payment().unwrap();
        let command = local.pending_command_id().unwrap();
        let paid = common::issued_payment(&mut local, &payment, command);
        assert!(matches!(&paid, MagicOutcome::Committed(_)));
        next = command.0 + 1;
    } else {
        assert!(matches!(&outcome, MagicOutcome::Committed(_)));
    }
    knight::resolve(&mut local, &mut next);
    cast(&mut local, &mut next, A, MEMNITE, None);
    knight::resolve(&mut local, &mut next);
    assert_eq!(life(&local), [18, 20]);
}
