//! Actual frozen continuous and scheduled producers beside ordinary payment.
use super::*;

#[test]
fn frozen_mana_value_animation_keeps_private_payment() {
    let scene = |hidden| {
        let mut game = board(
            hidden,
            &[
                ("Xenic Poltergeist", PlayerId(1), ZoneKind::Battlefield),
                ("The Hive", PlayerId(1), ZoneKind::Battlefield),
            ],
        );
        let source = game.object("Xenic Poltergeist", ZoneKind::Battlefield);
        let target = game.object("The Hive", ZoneKind::Battlefield);
        game.activate_target(source, crate::Target::Object(target));
        game.resolve();
        let current = game
            .fixture
            .engine
            .rules_query()
            .current_characteristics(target)
            .unwrap();
        assert_eq!(
            (current.power, current.toughness),
            (Some(5.into()), Some(5.into()))
        );
        game.payment()
    };
    assert_eq!(scene("Forest"), scene("Mountain"));
}

fn continuous(hidden: &str, spell_target: bool) -> Board {
    let mut board = board(
        hidden,
        if spell_target {
            &[
                ("Grizzly Bears", PlayerId(1), ZoneKind::Hand),
                ("Chaoslace", PlayerId(1), ZoneKind::Hand),
            ]
        } else {
            &[
                ("Mahamoti Djinn", PlayerId(1), ZoneKind::Battlefield),
                ("Earthbind", PlayerId(1), ZoneKind::Hand),
            ]
        },
    );
    if spell_target {
        let bear = board.object("Grizzly Bears", ZoneKind::Hand);
        board.driver.commit(
            &mut board.fixture.engine,
            PlayerId(1),
            MagicCommand::CastSpell { object: bear },
        );
        let spell = board.object("Chaoslace", ZoneKind::Hand);
        let target = board.object("Grizzly Bears", ZoneKind::Stack);
        board.driver.cast_target(
            &mut board.fixture.engine,
            PlayerId(1),
            spell,
            crate::Target::Object(target),
        );
        board.resolve();
        assert!(!board.fixture.engine.stack_objects().is_empty());
    } else {
        let spell = board.object("Earthbind", ZoneKind::Hand);
        let target = board.object("Mahamoti Djinn", ZoneKind::Battlefield);
        board.driver.cast_target(
            &mut board.fixture.engine,
            PlayerId(1),
            spell,
            crate::Target::Object(target),
        );
        while !board.fixture.engine.stack_objects().is_empty() {
            board.resolve();
        }
    }
    board
}

#[test]
fn frozen_dynamic_attachment_and_live_spell_effects_keep_private_payment() {
    for spell_target in [false, true] {
        assert_eq!(
            continuous("Forest", spell_target).payment(),
            continuous("Mountain", spell_target).payment()
        );
    }
}

fn exile(hidden: &str, retained: bool) -> Board {
    let mut board = board(
        hidden,
        if retained {
            &[
                ("Safe Haven", PlayerId(1), ZoneKind::Battlefield),
                ("Grizzly Bears", PlayerId(1), ZoneKind::Battlefield),
            ]
        } else {
            &[
                ("Icy Prison", PlayerId(1), ZoneKind::Hand),
                ("Grizzly Bears", PlayerId(1), ZoneKind::Battlefield),
            ]
        },
    );
    let target = board.object("Grizzly Bears", ZoneKind::Battlefield);
    if retained {
        let source = board.object("Safe Haven", ZoneKind::Battlefield);
        board.activate_target(source, crate::Target::Object(target));
    } else {
        let source = board.object("Icy Prison", ZoneKind::Hand);
        board.driver.commit(
            &mut board.fixture.engine,
            PlayerId(1),
            MagicCommand::CastSpell { object: source },
        );
        board.driver.pass_window(&mut board.fixture.engine);
        let choice = board
            .fixture
            .engine
            .pending_target_decision()
            .expect("Prison trigger target");
        let origin = board
            .fixture
            .engine
            .in_flight
            .as_ref()
            .unwrap()
            .meta
            .command_id
            .0;
        let outcome = submit(
            &mut board.fixture.engine,
            PlayerId(1),
            origin,
            choice.choose_single(crate::Target::Object(target)).unwrap(),
        );
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "Prison: {outcome:?}"
        );
    }
    board.resolve();
    board
}

#[test]
fn frozen_target_and_retained_exile_schedules_keep_private_payment() {
    for retained in [false, true] {
        assert_eq!(
            exile("Forest", retained).payment(),
            exile("Mountain", retained).payment()
        );
    }
}

fn marked(hidden: &str, cleanup: bool) -> Board {
    let mut board = board(
        hidden,
        &[
            ("Cyclopean Tomb", PlayerId(1), ZoneKind::Battlefield),
            ("Mountain", PlayerId(1), ZoneKind::Battlefield),
            ("Shatter", PlayerId(1), ZoneKind::Hand),
        ],
    );
    board.driver.finish_turn(&mut board.fixture.engine);
    board.driver.finish_turn(&mut board.fixture.engine);
    let source = board.object("Cyclopean Tomb", ZoneKind::Battlefield);
    let target = board.object("Mountain", ZoneKind::Battlefield);
    board.activate_target(source, crate::Target::Object(target));
    board.resolve();
    if cleanup {
        let shatter = board.object("Shatter", ZoneKind::Hand);
        board.driver.cast_target(
            &mut board.fixture.engine,
            PlayerId(1),
            shatter,
            crate::Target::Object(source),
        );
        while !board.fixture.engine.stack_objects().is_empty() {
            board.resolve();
        }
    }
    board
}

#[test]
fn frozen_marked_land_and_recurring_cleanup_keep_private_payment() {
    for cleanup in [false, true] {
        assert_eq!(
            marked("Forest", cleanup).payment(),
            marked("Mountain", cleanup).payment()
        );
    }
}

fn delayed(hidden: &str, name: &str) -> Board {
    let mut board = board(
        hidden,
        &[
            (
                name,
                PlayerId(1),
                if name == "Rakalite" {
                    ZoneKind::Battlefield
                } else {
                    ZoneKind::Hand
                },
            ),
            ("Grizzly Bears", PlayerId(1), ZoneKind::Battlefield),
        ],
    );
    let bear = board.object("Grizzly Bears", ZoneKind::Battlefield);
    if name == "Rakalite" {
        let source = board.object(name, ZoneKind::Battlefield);
        board.activate_target(source, crate::Target::Object(bear));
    } else {
        let spell = board.object(name, ZoneKind::Hand);
        board.driver.cast_target(
            &mut board.fixture.engine,
            PlayerId(1),
            spell,
            crate::Target::Object(bear),
        );
    }
    board.resolve();
    board
}

#[test]
fn frozen_end_step_upkeep_and_counter_rider_keep_private_payment() {
    for name in ["Rakalite", "Heal", "Sacred Boon"] {
        assert_eq!(
            delayed("Forest", name).payment(),
            delayed("Mountain", name).payment(),
            "{name}"
        );
    }
}

fn conditional_end_step(hidden: &str) -> Board {
    let mut board = board(
        hidden,
        &[
            ("Nettling Imp", PlayerId(2), ZoneKind::Battlefield),
            ("Grizzly Bears", PlayerId(1), ZoneKind::Battlefield),
        ],
    );
    let source = board.object("Nettling Imp", ZoneKind::Battlefield);
    let target = board.object("Grizzly Bears", ZoneKind::Battlefield);
    board.driver.commit(
        &mut board.fixture.engine,
        PlayerId(1),
        MagicCommand::PassPriority,
    );
    let outcome = board.driver.submit(
        &mut board.fixture.engine,
        PlayerId(2),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
        String::new(),
    );
    let MagicOutcome::Suspended(choice) = outcome else {
        panic!("Imp target: {outcome:?}")
    };
    board.driver.commit(
        &mut board.fixture.engine,
        PlayerId(2),
        choice.choose_single(crate::Target::Object(target)).unwrap(),
    );
    board.resolve();
    board
}

#[test]
fn frozen_conditional_end_step_keeps_private_payment() {
    assert_eq!(
        conditional_end_step("Forest").payment(),
        conditional_end_step("Mountain").payment()
    );
}
