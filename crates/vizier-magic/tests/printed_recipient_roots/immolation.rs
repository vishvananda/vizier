//! Soul Immolation's positive X announcement and payment through recipient roots.
use crate::common::{issued, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{CounterKindId, ObjectRole, PhaseKind, VariableId, ZoneKind};
use vizier_magic_wire::{
    CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    VariableSelection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SPELL: &str = "338747e8-bed8-4e60-8b19-5c2b80799477";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const SPELL_SOURCE: &str = r###"{"object":"card","lang":"en","id":"234b70df-8c34-4da7-946e-b8b55a8df390","oracle_id":"338747e8-bed8-4e60-8b19-5c2b80799477","name":"Soul Immolation","original_set_codes":[],"layout":"normal","mana_cost":"{3}{R}{R}","type_line":"Sorcery","oracle_text":"As an additional cost to cast this spell, blight X. X can't be greater than the greatest toughness among creatures you control. (Put X -1/-1 counters on a creature you control.)\nSoul Immolation deals X damage to each opponent and each creature they control.","power":null,"toughness":null,"loyalty":null,"defense":null,"keywords":[],"produced_mana":null,"colors":["R"],"color_identity":["R"],"color_indicator":null,"games":["paper","arena","mtgo"],"set":"ecl","collector_number":"156","scryfall_uri":"https://scryfall.com/card/ecl/156/soul-immolation?utm_source=api","all_parts":[],"card_faces":[]}"###;

fn setup() -> MagicEngine {
    let printed = vizier_content_magic_compiler::decode_scryfall_json_line(SPELL_SOURCE)
        .expect("supplied printed Soul Immolation");
    assert_eq!(printed.oracle_id, SPELL);
    let support = include_str!("mishra-command-sources.jsonl")
        .lines()
        .take(2)
        .collect::<Vec<_>>()
        .join("\n");
    let source = format!("{}\n{}", serde_json::to_string(&printed).unwrap(), support);
    let pack = wire_pack(&source);
    let mut rows = vec![
        (SPELL, A, ZoneKind::Hand),
        (BEAR, A, ZoneKind::Battlefield),
        (BEAR, B, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((MOUNTAIN, A, ZoneKind::Battlefield), 5));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (MOUNTAIN, player, ZoneKind::Library),
            4,
        ));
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
        MatchId([236; 16]),
        [236; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        turn.phase != PhaseKind::PrecombatMain || turn.step.is_some()
    } {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    tap_mana(&mut game, &mut id, A, MOUNTAIN, 5);
    game
}

fn bear(game: &MagicEngine, controller: PlayerId) -> ObjectId {
    let definition = game.card_pack().id_for_oracle(BEAR).unwrap();
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
        .unwrap()
        .iter()
        .copied()
        .find(|object| {
            let state = flow.objects().find(|(id, _)| id == object).unwrap().1;
            state
                .representation
                .card_like()
                .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                == Some(definition)
                && game.current_characteristics(*object).unwrap().controller == Some(controller)
        })
        .expect("controlled printed bear")
}

fn assert_bears(game: &MagicEngine, friendly_toughness: i64, enemy_damage: i64) {
    let friendly = bear(game, A);
    let enemy = bear(game, B);
    assert_eq!(
        game.current_characteristics(friendly)
            .unwrap()
            .toughness
            .unwrap()
            .get(),
        friendly_toughness
    );
    assert_eq!(
        game.current_characteristics(enemy)
            .unwrap()
            .toughness
            .unwrap()
            .get(),
        2
    );
    let flow = game.state().active_flow_context().unwrap();
    let friendly_state = flow.objects().find(|(id, _)| *id == friendly).unwrap().1;
    let count = friendly_state
        .counters
        .get(&CounterKindId(6))
        .map_or(0, |n| n.get());
    assert_eq!(count, 2 - friendly_toughness, "exact -1/-1 counter payment");
    let state = flow.objects().find(|(id, _)| *id == enemy).unwrap().1;
    let ObjectRole::Permanent(permanent) = &state.role else {
        panic!("enemy permanent")
    };
    assert_eq!(permanent.damage.marked.get(), enemy_damage);
}

fn begin(game: &mut MagicEngine, id: &mut u64) {
    let spell = object_in(game, Some(A), ZoneKind::Hand, SPELL);
    let outcome = issued(game, id, A, &MagicCommand::CastSpell { object: spell });
    assert!(
        matches!(outcome, MagicOutcome::SuspendedVariables(_)),
        "X announcement: {outcome:?}"
    );
}

#[test]
fn soul_immolation_x_bounds_survive_both_initial_roots() {
    let game = setup();
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "immolation", "before cast");
        let mut branch = root(&game, viewer).expect("independent ready root");
        let mut id = 1000 + u64::from(viewer.0) * 100;
        begin(&mut branch, &mut id);
        for observer in [A, B] {
            view_roundtrip_and_root(&branch, observer, "immolation", "X choice");
        }
        let chooser = root(&branch, A).expect("independent X chooser");
        let choice = chooser
            .pending_variable_decision()
            .expect("issued X decision");
        assert_eq!(choice.variables[0].maximum.get(), 2);
        assert!(choice.choose_x(1_i64.into()).is_some());
        assert!(choice.choose_x(2_i64.into()).is_some());
        assert!(choice.choose_x(3_i64.into()).is_none());
        assert!(choice.choose_x((-1_i64).into()).is_none());
        assert_bears(&chooser, 2, 0);
        let mut rejected = chooser.clone();
        let before = rejected.state().clone();
        let mut rejected_id = rejected.pending_command_id().unwrap().0;
        let forged = MagicCommand::ChooseVariables {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            variables: vec![VariableSelection {
                variable: VariableId(0),
                value: 3_i64.into(),
            }],
        };
        assert!(matches!(
            submit(&mut rejected, &mut rejected_id, A, forged),
            MagicOutcome::Rejected(CommandRejection::IllegalVariableDecision)
        ));
        assert_eq!(rejected.state(), &before);
    }
}

#[test]
fn soul_immolation_issued_payment_and_resolution_from_recipient_roots() {
    let game = setup();
    for viewer in [A, B] {
        let mut branch = root(&game, viewer).expect("independent ready root");
        let mut id = 2000 + u64::from(viewer.0) * 100;
        begin(&mut branch, &mut id);
        let mut payer = root(&branch, A).expect("independent X chooser");
        let choice = payer.pending_variable_decision().expect("X decision");
        let command = choice.choose_x(1_i64.into()).expect("positive X");
        id = payer.pending_command_id().unwrap().0;
        let outcome = issued(&mut payer, &mut id, A, &command);
        assert!(
            matches!(outcome, MagicOutcome::SuspendedPayment(_)),
            "payment decision: {outcome:?}"
        );
        for observer in [A, B] {
            view_roundtrip_and_root(&payer, observer, "immolation", "payment decision");
        }
        let mut payment_root = root(&payer, A).expect("independent payment root");
        let payment = payment_root
            .pending_payment()
            .expect("issued payment decision");
        assert_eq!(payment.player, A);
        id = payment_root.pending_command_id().unwrap().0;
        let payer = bear(&payment_root, A);
        payment::pay_blight(&mut payment_root, &mut id, &payment, payer);
        assert_bears(&payment_root, 1, 0);
        assert_eq!(
            payment_root.state().root_instance().players[&A].life.get(),
            20
        );
        assert_eq!(
            payment_root.state().root_instance().players[&B].life.get(),
            20
        );
        object_in(&payment_root, None, ZoneKind::Stack, SPELL);
        for observer in [A, B] {
            view_roundtrip_and_root(&payment_root, observer, "immolation", "paid spell");
            let mut resolved = root(&payment_root, observer).expect("independent paid root");
            let mut next = id + 1000 + u64::from(observer.0) * 100;
            resolve(&mut resolved, &mut next);
            assert_bears(&resolved, 1, 1);
            assert_eq!(resolved.state().root_instance().players[&A].life.get(), 20);
            assert_eq!(resolved.state().root_instance().players[&B].life.get(), 19);
            object_in(&resolved, Some(A), ZoneKind::Graveyard, SPELL);
            for recipient in [A, B] {
                view_roundtrip_and_root(&resolved, recipient, "immolation", "resolved spell");
            }
        }
        assert_bears(&payment_root, 1, 0);
    }
}

#[path = "immolation/keeper_bound.rs"]
mod keeper_bound;

#[path = "immolation/payment.rs"]
mod payment;
