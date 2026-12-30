//! Tam's recipient-relative color restriction and its changing target set.
use crate::common::{issued, issued_payment, pass, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target,
    ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const TAM: &str = "096a878e-cff0-430a-90b5-031ecb9bfe1b";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const BEETLE: &str = "3f79603a-3173-404e-8c69-b2254c1270dc";
const MUTATION: &str = "058a8475-649f-433a-b258-42bc03bf40ba";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const TAM_SOURCE: &str = r#"{"id":"6cb0f825-b75b-4f2a-803c-08142ca07e76","oracle_id":"096a878e-cff0-430a-90b5-031ecb9bfe1b","name":"Tam, Mindful First-Year","original_set_codes":[],"layout":"normal","mana_cost":"{1}{G/U}","type_line":"Legendary Creature — Gorgon Wizard","oracle_text":"Each other creature you control has hexproof from each of its colors.\n{T}: Target creature you control becomes all colors until end of turn.","power":"2","toughness":"2","loyalty":null,"defense":null,"keywords":[],"produced_mana":null,"colors":["G","U"],"color_identity":["G","U"],"color_indicator":null,"games":["paper"],"set":"ecl","collector_number":"245","scryfall_uri":null,"all_parts":[],"card_faces":[]}"#;

fn fixture() -> (MagicEngine, u64) {
    let source = format!(
        "{}\n{}\n",
        TAM_SOURCE,
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/game/testdata/printed-knight-hexproof-sources.jsonl"
        ))
    );
    let pack = wire_pack(&source);
    let mut rows = vec![
        (TAM, A, ZoneKind::Battlefield),
        (BEAR, A, ZoneKind::Battlefield),
        (BEETLE, A, ZoneKind::Battlefield),
        (MUTATION, B, ZoneKind::Hand),
        (SWAMP, B, ZoneKind::Battlefield),
        (SWAMP, B, ZoneKind::Battlefield),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((SWAMP, player, ZoneKind::Library), 6));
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
        MatchId([73; 16]),
        [73; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..30 {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        if turn.player.active() == Some(A)
            && turn.phase == PhaseKind::PrecombatMain
            && turn.step.is_none()
        {
            return (game, id);
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("first main phase");
}

fn views(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "tam", stage);
    }
}

fn activate(game: &mut MagicEngine, id: &mut u64) {
    let tam = object_in(game, None, ZoneKind::Battlefield, TAM);
    let MagicOutcome::Suspended(choice) = issued(
        game,
        id,
        A,
        &MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: tam,
                ability_ordinal: 1,
            },
        },
    ) else {
        panic!("Tam's target decision")
    };
    views(game, "activation target");
    let bear = object_in(game, None, ZoneKind::Battlefield, BEAR);
    let command = choice
        .choose_single(Target::Object(bear))
        .expect("own creature");
    *id = game.pending_command_id().unwrap().0;
    match issued(game, id, A, &command) {
        MagicOutcome::Committed(_) => {}
        MagicOutcome::SuspendedPayment(payment) => {
            let pending_id = game.pending_command_id().unwrap();
            issued_payment(game, &payment, ClientCommandId(pending_id.0));
            *id = pending_id.0 + 1;
        }
        outcome => panic!("activation payment: {outcome:?}"),
    }
    views(game, "activation on stack");
    resolve(game, id);
    views(game, "activation resolved");
}

fn opponent_choice(game: &mut MagicEngine, id: &mut u64, all_colors: bool) {
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    tap_mana(game, id, B, SWAMP, 2);
    let spell = object_in(game, Some(B), ZoneKind::Hand, MUTATION);
    let MagicOutcome::Suspended(decision) =
        issued(game, id, B, &MagicCommand::CastSpell { object: spell })
    else {
        panic!("opponent target decision")
    };
    let bear = object_in(game, None, ZoneKind::Battlefield, BEAR);
    let beetle = object_in(game, None, ZoneKind::Battlefield, BEETLE);
    let tam = object_in(game, None, ZoneKind::Battlefield, TAM);
    assert_eq!(
        decision.choose_single(Target::Object(bear)).is_some(),
        !all_colors
    );
    assert!(decision.choose_single(Target::Object(beetle)).is_none());
    assert!(
        decision.choose_single(Target::Object(tam)).is_some(),
        "Tam is not another creature"
    );
    views(game, "opponent target decision");
    let mut copy = root(game, B).expect("opponent's independent target root");
    let pending = copy
        .pending_target_decision()
        .expect("restored target decision");
    let bear = object_in(&copy, None, ZoneKind::Battlefield, BEAR);
    let beetle = object_in(&copy, None, ZoneKind::Battlefield, BEETLE);
    let tam = object_in(&copy, None, ZoneKind::Battlefield, TAM);
    assert_eq!(
        pending.choose_single(Target::Object(bear)).is_some(),
        !all_colors
    );
    assert!(pending.choose_single(Target::Object(beetle)).is_none());
    let command = pending
        .choose_single(Target::Object(tam))
        .expect("Tam remains legal");
    assert!(
        copy.player_view_action_for_command(
            &mut ViewerProjection::for_player_view(B, 7),
            B,
            &command
        )
        .is_ok()
    );
    assert!(
        copy.player_view_action_for_command(
            &mut ViewerProjection::for_player_view(A, 7),
            A,
            &command
        )
        .is_err()
    );
    let mut copy_id = copy.pending_command_id().unwrap().0;
    let MagicOutcome::SuspendedPayment(payment) = issued(&mut copy, &mut copy_id, B, &command)
    else {
        panic!("opponent payment")
    };
    let pending_id = copy.pending_command_id().unwrap();
    issued_payment(&mut copy, &payment, ClientCommandId(pending_id.0));
    copy_id = pending_id.0 + 1;
    resolve(&mut copy, &mut copy_id);
    assert_eq!(
        copy.current_characteristics(tam)
            .unwrap()
            .power
            .unwrap()
            .get(),
        5
    );
    views(&copy, "opponent spell resolved");
}

#[test]
fn printed_tam_color_hexproof_and_activation_survive_recipient_roots() {
    let (game, _) = fixture();
    views(&game, "initial");
    for viewer in [A, B] {
        for all_colors in [false, true] {
            let mut branch = root(&game, viewer).expect("initial independent root");
            let mut id = 1000 + 100 * u64::from(viewer.0) + u64::from(all_colors) * 10;
            if all_colors {
                activate(&mut branch, &mut id);
            }
            opponent_choice(&mut branch, &mut id, all_colors);
        }
    }
}
