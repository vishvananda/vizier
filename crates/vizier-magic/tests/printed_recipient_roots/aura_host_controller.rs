//! Aura grant reads its host's layer-two controller without reentering types.
use crate::common::{finish_payment, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire as wire;
use wire::state::ZoneKind;
use wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const MYSTIC: &str = "c0a4f47c-c7f9-4b95-aa1b-30580e4cf030";
const PRESENCE: &str = "3d8ac41c-0566-48b2-a744-39db2f72272c";
const LIGNIFY: &str = "63625b26-3a19-4c3c-b18a-91247bb2a40c";
const CONFISCATE: &str = "d599a38c-7719-443e-bb59-55bd43a8fee6";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

fn pack() -> wire::CardPack {
    let source = format!(
        "{}\n{}",
        include_str!("aura_host_controller-sources.jsonl").trim(),
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/game/testdata/printed-knight-hexproof-sources.jsonl"
        ))
        .trim()
    );
    wire_pack(&source)
}
fn card(
    pack: &wire::CardPack,
    oracle: &str,
    owner: PlayerId,
    zone: ZoneKind,
    attached_to: Option<usize>,
) -> PuzzleCard {
    PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to,
    }
}
fn fixture(aura: &str, host_owner: PlayerId, mystic: bool) -> MagicEngine {
    let pack = pack();
    let host = if aura == LIGNIFY { BEAR } else { FOREST };
    let mut cards = vec![
        card(&pack, host, host_owner, ZoneKind::Battlefield, None),
        card(&pack, aura, A, ZoneKind::Hand, None),
        card(&pack, SWAMP, A, ZoneKind::Battlefield, None),
    ];
    if mystic {
        cards.push(card(&pack, MYSTIC, A, ZoneKind::Battlefield, None));
    }
    if aura == LIGNIFY {
        cards.push(card(&pack, FOREST, A, ZoneKind::Battlefield, None));
    }
    for player in [A, B] {
        for _ in 0..4 {
            cards.push(card(&pack, FOREST, player, ZoneKind::Library, None));
        }
    }
    MagicEngine::new_puzzle(
        MatchId([73; 16]),
        [73; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}
fn issued(engine: &mut MagicEngine, id: &mut u64, command: &MagicCommand) -> MagicOutcome {
    let mut projection = ViewerProjection::for_player_view(A, 7);
    let action = engine
        .player_view_action_for_command(&mut projection, A, command)
        .expect("issued action");
    let action = wire::decode_recipient_action(&wire::encode_recipient_action(&action)).unwrap();
    assert!(
        engine
            .player_view_dispatch(
                &mut ViewerProjection::for_player_view(B, 7),
                &action,
                ActorId(102),
                ClientCommandId(*id)
            )
            .is_err()
    );
    let (meta, bound) = engine
        .player_view_dispatch(&mut projection, &action, ActorId(101), ClientCommandId(*id))
        .unwrap();
    assert_eq!(&bound, command);
    let outcome = engine.submit(meta, bound);
    if matches!(outcome, MagicOutcome::Committed(_)) {
        *id += 1;
        assert!(
            engine
                .player_view_dispatch(&mut projection, &action, ActorId(101), ClientCommandId(*id))
                .is_err(),
            "completed action must be stale"
        );
    }
    outcome
}
fn check(engine: &MagicEngine, aura: &str, host: &str, has_armor: bool) {
    let source = object_in(engine, None, ZoneKind::Battlefield, aura);
    let host = object_in(engine, None, ZoneKind::Battlefield, host);
    let armor = engine
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for("Umbra armor")
        .expect("armor keyword");
    assert_eq!(
        engine
            .current_characteristics(source)
            .unwrap()
            .keywords
            .contains(&armor),
        has_armor
    );
    let types = engine.current_characteristics(host).unwrap().type_line;
    let name = if aura == LIGNIFY { "Treefolk" } else { "Swamp" };
    let subtype = engine
        .card_pack()
        .catalog()
        .registries
        .subtypes
        .id_for(name)
        .unwrap();
    assert!(types.subtypes.contains(&subtype));
    if aura == LIGNIFY {
        let current = engine.current_characteristics(host).unwrap();
        assert_eq!(current.power.unwrap().get(), 0);
        assert_eq!(current.toughness.unwrap().get(), 4);
    }
}
fn cast_and_check(engine: &mut MagicEngine, id: &mut u64, aura: &str, host: &str, armor: bool) {
    tap_mana(engine, id, A, SWAMP, 1);
    if aura == LIGNIFY {
        tap_mana(engine, id, A, FOREST, 1);
    }
    let spell = object_in(engine, Some(A), ZoneKind::Hand, aura);
    let target = object_in(engine, None, ZoneKind::Battlefield, host);
    let MagicOutcome::Suspended(choice) =
        issued(engine, id, &MagicCommand::CastSpell { object: spell })
    else {
        panic!("Aura target")
    };
    let command = choice
        .choose_single(Target::Object(target))
        .expect("legal host");
    let result = issued(engine, id, &command);
    finish_payment(engine, id, result);
    resolve(engine, id);
    check(engine, aura, host, armor);
}
#[test]
fn aura_host_control_and_layer_four_change_continue_from_both_recipient_roots() {
    for (aura, host, owner, mystic, armor) in [
        (PRESENCE, FOREST, A, true, true),
        (PRESENCE, FOREST, A, false, false),
        (PRESENCE, FOREST, B, true, false),
        (LIGNIFY, BEAR, A, true, true),
    ] {
        let engine = fixture(aura, owner, mystic);
        for viewer in [A, B] {
            view_roundtrip_and_root(&engine, viewer, "Aura host control", "before cast");
        }
        let mut native = engine.clone();
        let mut id = 1000;
        cast_and_check(&mut native, &mut id, aura, host, armor);
        for viewer in [A, B] {
            let mut branch = root(&engine, viewer).expect("recipient root");
            let mut branch_id = 2000;
            cast_and_check(&mut branch, &mut branch_id, aura, host, armor);
            assert_eq!(
                branch.semantic_reference_graph(viewer).unwrap(),
                native.semantic_reference_graph(viewer).unwrap()
            );
        }
    }
}
fn controlled_host(host_owner: PlayerId, controller: PlayerId) -> MagicEngine {
    let pack = pack();
    let mut cards = vec![
        card(&pack, FOREST, host_owner, ZoneKind::Battlefield, None),
        card(&pack, PRESENCE, A, ZoneKind::Battlefield, Some(0)),
        card(
            &pack,
            CONFISCATE,
            controller,
            ZoneKind::Battlefield,
            Some(0),
        ),
        card(&pack, MYSTIC, A, ZoneKind::Battlefield, None),
    ];
    for player in [A, B] {
        for _ in 0..4 {
            cards.push(card(&pack, FOREST, player, ZoneKind::Library, None));
        }
    }
    MagicEngine::new_puzzle(
        MatchId([74; 16]),
        [74; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}
#[test]
fn aura_grant_follows_actual_layer_two_controller_after_control_change() {
    for (owner, controller, armor) in [(B, A, true), (A, B, false)] {
        let engine = controlled_host(owner, controller);
        let host = object_in(&engine, None, ZoneKind::Battlefield, FOREST);
        assert_eq!(
            engine.current_characteristics(host).unwrap().controller,
            Some(controller)
        );
        check(&engine, PRESENCE, FOREST, armor);
        for viewer in [A, B] {
            view_roundtrip_and_root(&engine, viewer, "Aura host control", "control change");
            let branch = root(&engine, viewer).expect("controller recipient root");
            let host = object_in(&branch, None, ZoneKind::Battlefield, FOREST);
            assert_eq!(
                branch.current_characteristics(host).unwrap().controller,
                Some(controller)
            );
            check(&branch, PRESENCE, FOREST, armor);
        }
    }
}
