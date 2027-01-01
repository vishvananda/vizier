use crate::knight;
use crate::spell_observers::{A, B, MEMNITE, cast, check_actor, fixture, life};
use vizier_magic_wire::Target;
use vizier_magic_wire::state::ZoneKind::{Battlefield, Graveyard, Hand};

const SOURCE: &str = include_str!("dragonlord_kolaghan.jsonl");
const DRAGON: &str = "5ff89859-ddfd-48e5-8423-57b3956173ac";
const ORNITHOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const PURGE: &str = "9db5aa54-3deb-45ee-82a2-e88a4367c6d9";

#[test]
fn graveyard_match_is_fixed_when_the_spell_is_cast() {
    let (mut game, mut id) = fixture(
        SOURCE,
        &[
            (DRAGON, B, Battlefield),
            (MEMNITE, A, Hand),
            (MEMNITE, A, Graveyard),
            (PURGE, A, Hand),
            (SWAMP, A, Battlefield),
        ],
    );
    for viewer in [A, B] {
        let mut local = knight::root(&game, viewer).unwrap();
        let mut next = 100;
        cast(&mut local, &mut next, A, MEMNITE, None);
        knight::resolve(&mut local, &mut next);
        assert_eq!(life(&local), [10, 20]);
    }
    cast(&mut game, &mut id, A, MEMNITE, None);
    check_actor(&game, A, [10, 20]);
    let old = knight::object_in(&game, Some(A), Graveyard, MEMNITE);
    cast(&mut game, &mut id, A, PURGE, Some(Target::Object(old)));
    knight::resolve(&mut game, &mut id);
    assert_eq!(crate::common::region(&game, A, Graveyard).len(), 1);
    assert_eq!(life(&game), [20, 20]);
    check_actor(&game, A, [10, 20]);
    knight::resolve(&mut game, &mut id);
    knight::resolve(&mut game, &mut id);
    assert_eq!(life(&game), [10, 20]);
    knight::object_in(&game, None, Battlefield, MEMNITE);
}

#[test]
fn matching_only_the_other_graveyard_is_insufficient() {
    let (game, _) = fixture(
        SOURCE,
        &[
            (DRAGON, B, Battlefield),
            (MEMNITE, A, Hand),
            (ORNITHOPTER, A, Graveyard),
            (MEMNITE, B, Graveyard),
        ],
    );
    for viewer in [A, B] {
        let mut local = knight::root(&game, viewer).unwrap();
        let mut next = 300;
        cast(&mut local, &mut next, A, MEMNITE, None);
        knight::resolve(&mut local, &mut next);
        assert_eq!(life(&local), [20, 20]);
        knight::object_in(&local, None, Battlefield, MEMNITE);
    }
}

#[test]
fn a_third_players_graveyard_and_life_are_their_own() {
    use crate::spell_observers::{RUBY, THIRD, multiplayer, next_main, resolve_three};

    const JET: &str = "0677f49e-f8bf-4349-af52-2ccde9287c2e";
    const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
    let mut game = multiplayer(
        SOURCE,
        [
            &[RUBY, RUBY, RUBY, RUBY, RUBY, JET, DRAGON],
            &[MEMNITE; 7],
            &[RUBY, MEMNITE, SHOCK, MEMNITE, RUBY, SHOCK, MEMNITE],
        ],
    );
    let mut id = 1;
    for oracle in [RUBY, RUBY, RUBY, RUBY, RUBY, JET] {
        cast(&mut game, &mut id, A, oracle, None);
        resolve_three(&mut game, &mut id);
    }
    knight::tap_mana(&mut game, &mut id, A, RUBY, 5);
    knight::tap_mana(&mut game, &mut id, A, JET, 1);
    cast(&mut game, &mut id, A, DRAGON, None);
    resolve_three(&mut game, &mut id);
    next_main(&mut game, &mut id, B);
    cast(&mut game, &mut id, B, MEMNITE, None);
    resolve_three(&mut game, &mut id);
    let victim = knight::object_in(&game, None, Battlefield, MEMNITE);
    next_main(&mut game, &mut id, THIRD);
    cast(&mut game, &mut id, THIRD, RUBY, None);
    resolve_three(&mut game, &mut id);
    knight::tap_mana(&mut game, &mut id, THIRD, RUBY, 1);
    // Put a Memnite in B's graveyard. The same name in another player's
    // graveyard alone must not punish the third player.
    cast(
        &mut game,
        &mut id,
        THIRD,
        SHOCK,
        Some(Target::Object(victim)),
    );
    resolve_three(&mut game, &mut id);
    cast(&mut game, &mut id, THIRD, MEMNITE, None);
    resolve_three(&mut game, &mut id);
    assert_eq!(life(&game), [20, 20]);
    assert_eq!(
        game.state().active_instance().players[&THIRD].life.get(),
        20
    );
    let own = knight::object_in(&game, None, Battlefield, MEMNITE);
    cast(&mut game, &mut id, THIRD, RUBY, None);
    resolve_three(&mut game, &mut id);
    knight::tap_mana(&mut game, &mut id, THIRD, RUBY, 1);
    cast(&mut game, &mut id, THIRD, SHOCK, Some(Target::Object(own)));
    resolve_three(&mut game, &mut id);
    cast(&mut game, &mut id, THIRD, MEMNITE, None);
    resolve_three(&mut game, &mut id);
    assert_eq!(life(&game), [20, 20]);
    assert_eq!(
        game.state().active_instance().players[&THIRD].life.get(),
        10
    );
    resolve_three(&mut game, &mut id);
}
