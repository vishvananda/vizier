//! Announced modes, successive color decisions and the source of restricted mana.
use crate::common::{advance_quietly, issued, issued_payment, pass, submit, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{
    Color, DecisionValue, ManaExpiry, ManaKind, ManaUnit, ModeId, ObjectRole, PhaseKind,
    RulesSource, ZoneKind,
};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PuzzleCard, PuzzleSetup,
    SimulationError,
};

const SOURCE: &str = include_str!("open_the_omenpaths.jsonl");
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const OPEN: &str = "9ac01998-6e26-4ba5-b66c-614ec831caef";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const GOBLIN: &str = "878b6808-48af-4047-ac35-bfc58bf92e7d";
const ANTHEM: &str = "e3886fe8-9b76-4613-8891-4ec74657c087";

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (OPEN, A, ZoneKind::Hand),
        (ANTHEM, A, ZoneKind::Hand),
        (GOBLIN, A, ZoneKind::Hand),
        (MEMNITE, A, ZoneKind::Hand),
        (BEAR, A, ZoneKind::Battlefield),
        (CRAB, B, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((MOUNTAIN, A, ZoneKind::Battlefield), 3));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, player, ZoneKind::Library), 4));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([117; 16]),
        [117; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    loop {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            break;
        }
        committed(&pass(&mut game, &mut id));
    }
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        object_in(&copy, Some(A), ZoneKind::Hand, OPEN);
    }
    (game, id)
}

#[track_caller]
fn committed(result: &MagicOutcome) {
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
}

fn pool(game: &MagicEngine) -> &[ManaUnit] {
    &game.state().active_instance().players.get(&A).unwrap().mana
}

fn acting_root(game: &MagicEngine) -> MagicEngine {
    assert!(matches!(
        root(game, B),
        Err(SimulationError::IncompleteKnowledge)
    ));
    root(game, A).expect("decision authority reconstructs the continuation")
}

fn cast(game: &mut MagicEngine, id: &mut u64, oracle: &str) -> MagicOutcome {
    let object = object_in(game, Some(A), ZoneKind::Hand, oracle);
    issued(game, id, A, &MagicCommand::CastSpell { object })
}

fn pay(game: &mut MagicEngine, id: &mut u64) {
    let pending = game.pending_payment().unwrap();
    let command = game.pending_command_id().unwrap();
    committed(&issued_payment(game, &pending, command));
    *id = command.0 + 1;
}

fn announce(mode: ModeId) -> (MagicEngine, u64) {
    let (mut game, mut id) = fixture();
    assert!(matches!(
        cast(&mut game, &mut id, OPEN),
        MagicOutcome::SuspendedModes(_)
    ));
    let mut game = acting_root(&game);
    let choice = game.pending_mode_decision().unwrap();
    assert_eq!((choice.minimum, choice.maximum), (1, 1));
    assert_eq!(choice.modes, [ModeId(1), ModeId(2)]);
    assert!(choice.choose_none().is_none());
    assert!(choice.choose_modes(choice.modes.clone()).is_none());
    let command = choice.choose_modes(vec![mode]).unwrap();
    id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(&mut game, &mut id, A, &command),
        MagicOutcome::SuspendedPayment(_)
    ));
    let mut game = acting_root(&game);
    pay(&mut game, &mut id);
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        let object = object_in(&copy, None, ZoneKind::Stack, OPEN);
        let ObjectRole::Spell(spell) = &copy.state().active_object(object).unwrap().role else {
            panic!("expected the announced spell")
        };
        assert_eq!(spell.choices.modes, [mode]);
        assert!(pool(&copy).is_empty());
        assert!(copy.pending_value_decision().is_none());
    }
    (game, id)
}

fn answer(game: &mut MagicEngine, color: Color) -> MagicOutcome {
    let choice = game.pending_value_decision().unwrap();
    assert_eq!((choice.player, choice.authority), (A, A));
    let mut id = game.pending_command_id().unwrap().0;
    issued(
        game,
        &mut id,
        A,
        &MagicCommand::ChooseValue {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            value: DecisionValue::Color(color),
        },
    )
}

fn first_question() -> MagicEngine {
    let (mut game, mut id) = announce(ModeId(1));
    committed(&pass(&mut game, &mut id));
    let outcome = pass(&mut game, &mut id);
    assert!(
        matches!(
            outcome,
            MagicOutcome::SuspendedValueChoice(_) | MagicOutcome::Committed(_)
        ),
        "{outcome:?}"
    );
    let game = acting_root(&game);
    assert!(pool(&game).is_empty());
    assert_eq!(
        game.pending_value_decision().unwrap().candidates,
        Color::ALL.map(DecisionValue::Color)
    );
    game
}

fn second_question(mut game: MagicEngine, first: Color) -> MagicEngine {
    let result = answer(&mut game, first);
    assert!(
        matches!(
            result,
            MagicOutcome::SuspendedValueChoice(_) | MagicOutcome::Committed(_)
        ),
        "{result:?}"
    );
    let game = acting_root(&game);
    assert!(pool(&game).is_empty());
    let choice = game.pending_value_decision().unwrap();
    assert_eq!(
        choice.candidates,
        Color::ALL
            .into_iter()
            .filter(|color| *color != first)
            .map(DecisionValue::Color)
            .collect::<Vec<_>>()
    );
    let mut invalid = game.clone();
    let mut id = invalid.pending_command_id().unwrap().0;
    let before = invalid.state().clone();
    let repeated = MagicCommand::ChooseValue {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        value: DecisionValue::Color(first),
    };
    assert!(matches!(
        submit(&mut invalid, &mut id, A, repeated),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(invalid.state(), &before);
    assert_eq!(invalid.pending_value_decision(), Some(choice));
    game
}

#[test]
fn excludes_each_first_color_and_rejects_tampered_options() {
    let question = first_question();
    for first in Color::ALL {
        let game = second_question(question.clone(), first);
        assert!(matches!(
            root_with_graph(&game, A, |graph| {
                let pending = graph.pending_value_choice.as_mut().unwrap();
                pending.candidates.push(DecisionValue::Color(first));
            }),
            Err(SimulationError::InvalidObservation)
        ));
    }
}

fn check_pair(game: &MagicEngine) {
    let [white, green] = pool(game) else {
        panic!("the pair must produce exactly two groups")
    };
    assert_eq!((white.kind, green.kind), (ManaKind::White, ManaKind::Green));
    assert_eq!(white.restrictions, green.restrictions);
    assert_eq!(white.source, green.source);
    let retired = object_in(game, Some(A), ZoneKind::Graveyard, OPEN);
    for unit in [white, green] {
        assert!(game.object_reference_matches(&unit.source, retired));
        assert_ne!(
            game.object_reference_incarnation(&unit.source).unwrap(),
            retired
        );
        assert!(unit.is_restricted());
        assert_eq!(unit.amount.get(), 2);
        assert_eq!(unit.expires, ManaExpiry::Step);
    }
}

fn check_payment(game: &MagicEngine) {
    let [left] = pool(game) else {
        panic!("expected one remaining unit")
    };
    assert_eq!((left.kind, left.amount.get()), (ManaKind::Green, 1));
    assert!(left.is_restricted());
    let anthem = object_in(game, None, ZoneKind::Stack, ANTHEM);
    let ObjectRole::Spell(spell) = &game.state().active_object(anthem).unwrap().role else {
        panic!("expected the paid enchantment spell")
    };
    let mut paid = [0_i64; 2];
    for entry in &spell.payment.payments {
        assert_eq!(entry.source, RulesSource::Object(left.source.clone()));
        assert_eq!(entry.restrictions, left.restrictions);
        if entry.kind == ManaKind::Green {
            assert_eq!(entry.produced_by, left.produced_by);
            paid[1] += entry.amount.get();
        } else {
            assert_eq!(entry.kind, ManaKind::White);
            paid[0] += entry.amount.get();
        }
    }
    assert_eq!(paid, [2, 1]);
}

#[test]
fn both_recipients_spend_from_the_departed_source_and_expire_the_rest() {
    let mut game = second_question(first_question(), Color::White);
    committed(&answer(&mut game, Color::Green));
    check_pair(&game);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        check_pair(&copy);
        let mut id = 101;
        let result = cast(&mut copy, &mut id, ANTHEM);
        if matches!(result, MagicOutcome::SuspendedPayment(_)) {
            copy = acting_root(&copy);
            pay(&mut copy, &mut id);
        } else {
            committed(&result);
        }
        check_payment(&copy);
        for seat in [A, B] {
            check_payment(&root(&copy, seat).unwrap());
        }
        resolve(&mut copy, &mut id);
        assert_eq!(power(&copy, BEAR), 3);
        assert_eq!(pool(&copy).len(), 1);
        resolve(&mut copy, &mut id);
        let context = copy.state().active_flow_context().unwrap();
        assert_eq!(context.flow().turn.phase, PhaseKind::Combat);
        assert!(pool(&copy).is_empty());
        for seat in [A, B] {
            assert!(pool(&root(&copy, seat).unwrap()).is_empty());
        }
    }
}

#[test]
fn spent_restriction_covers_a_creature_kicker() {
    let mut game = second_question(first_question(), Color::Red);
    committed(&answer(&mut game, Color::Green));
    let mut id = 301;
    let MagicOutcome::SuspendedPayment(payment) = cast(&mut game, &mut id, GOBLIN) else {
        panic!("kicker election")
    };
    assert!(payment.kicker_available);
    let kick = MagicCommand::ChoosePayment {
        decision_id: payment.id,
        decision_revision: payment.expected_revision,
        choice: ManaPaymentChoice::Kick,
    };
    assert!(matches!(
        issued(&mut game, &mut id, A, &kick),
        MagicOutcome::SuspendedPayment(_)
    ));
    let mut game = acting_root(&game);
    pay(&mut game, &mut id);
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        let [left] = pool(&copy) else {
            panic!("only green mana should remain")
        };
        assert_eq!((left.kind, left.amount.get()), (ManaKind::Green, 2));
        assert!(left.is_restricted());
        let goblin = object_in(&copy, None, ZoneKind::Stack, GOBLIN);
        let ObjectRole::Spell(spell) = &copy.state().active_object(goblin).unwrap().role else {
            panic!("kicked creature spell")
        };
        assert_eq!(spell.choices.times_kicked, 1);
        let mut spent = 0;
        for entry in &spell.payment.payments {
            assert_eq!(entry.kind, ManaKind::Red);
            assert_eq!(entry.source, RulesSource::Object(left.source.clone()));
            assert_eq!(entry.restrictions, left.restrictions);
            spent += entry.amount.get();
        }
        assert_eq!(spent, 2);
    }
}

fn power(game: &MagicEngine, oracle: &str) -> i64 {
    let object = object_in(game, None, ZoneKind::Battlefield, oracle);
    game.current_characteristics(object)
        .unwrap()
        .power
        .unwrap()
        .get()
}

#[test]
fn pump_snapshots_the_team_and_expires_at_cleanup() {
    let (mut game, mut id) = announce(ModeId(2));
    resolve(&mut game, &mut id);
    assert!(pool(&game).is_empty());
    let result = cast(&mut game, &mut id, MEMNITE);
    if matches!(result, MagicOutcome::SuspendedPayment(_)) {
        pay(&mut game, &mut id);
    } else {
        committed(&result);
    }
    resolve(&mut game, &mut id);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        assert_eq!(power(&copy, BEAR), 3);
        assert_eq!(power(&copy, CRAB), 1);
        assert_eq!(power(&copy, MEMNITE), 1);
        assert!(pool(&copy).is_empty());
        let mut id = 201;
        for _ in 0..48 {
            let context = copy.state().active_flow_context().unwrap();
            if context.flow().turn.normal_turn_player == B {
                break;
            }
            committed(&advance_quietly(&mut copy, &mut id));
        }
        let context = copy.state().active_flow_context().unwrap();
        assert_eq!(context.flow().turn.normal_turn_player, B);
        assert_eq!(power(&copy, BEAR), 2);
        assert_eq!(power(&copy, MEMNITE), 1);
    }
}
