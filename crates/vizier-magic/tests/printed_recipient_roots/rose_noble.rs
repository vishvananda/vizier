//! Source-only candidate: Rose Noble's printed Doctor cast trigger.
use crate::common::{issued, issued_payment, pass, region, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, PriorityState, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ROSE: &str = "cf66067b-8f5e-46f6-9d61-cffb8875d858";
const DOCTOR: &str = "5611b70d-f8d1-4a8f-b9a2-a356264a7c46";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const BEAR: &str = "ec49dfcf-d16d-4621-af4b-4a6f09043221";
const SOURCE: &str = r#"{"id":"39edd98a-2ee9-4799-9194-5b5a3efb6255","oracle_id":"cf66067b-8f5e-46f6-9d61-cffb8875d858","name":"Rose Noble","original_set_codes":[],"layout":"normal","mana_cost":"{3}{U}","type_line":"Legendary Creature — Human","oracle_text":"Ward {2}\nWhenever you cast a Doctor spell or creature spell with doctor's companion, draw a card.\nDoctor's companion (You can have two commanders if the other is the Doctor.)","power":"2","toughness":"3","loyalty":null,"defense":null,"keywords":["Ward","Doctor's companion"],"produced_mana":null,"colors":["U"],"color_identity":["U"],"color_indicator":null,"games":["paper"],"set":"sld","collector_number":"1580","scryfall_uri":"https://scryfall.com/card/sld/1580/rose-noble?utm_source=api","all_parts":[],"card_faces":[]}
{"id":null,"oracle_id":"5611b70d-f8d1-4a8f-b9a2-a356264a7c46","name":"The First Doctor","original_set_codes":["WHO"],"layout":"normal","mana_cost":"{1}{W}{U}","type_line":"Legendary Creature — Time Lord Doctor","oracle_text":"When The First Doctor enters, search your library and/or graveyard for a card named TARDIS, reveal it, and put it into your hand. If you search your library this way, shuffle.\nWhenever you cast a spell with cascade, put a +1/+1 counter on target artifact or creature.","power":"2","toughness":"2","loyalty":null,"defense":null,"keywords":[],"produced_mana":null,"colors":["U","W"],"color_identity":["U","W"],"color_indicator":null,"games":["paper"],"set":"WHO","collector_number":"128","scryfall_uri":null,"all_parts":[{"id":"e4462460-caf0-4795-a60a-72fa877fd9b8","component":"combo_piece","name":"The First Doctor","type_line":"Legendary Creature — Time Lord Doctor","uri":"https://api.scryfall.com/cards/e4462460-caf0-4795-a60a-72fa877fd9b8"},{"id":"694373e5-91f4-4092-a05d-ab721a9d633a","component":"combo_piece","name":"TARDIS","type_line":"Artifact — Vehicle","uri":"https://api.scryfall.com/cards/694373e5-91f4-4092-a05d-ab721a9d633a"}],"card_faces":[]}
{"id":null,"oracle_id":"b2c6aa39-2d2a-459c-a555-fb48ba993373","name":"Island","original_set_codes":["LEA"],"layout":"normal","mana_cost":"","type_line":"Basic Land — Island","oracle_text":"({T}: Add {U}.)","power":null,"toughness":null,"loyalty":null,"defense":null,"keywords":[],"produced_mana":["U"],"colors":[],"color_identity":["U"],"color_indicator":null,"games":["paper"],"set":"2ED","collector_number":"291","scryfall_uri":null,"all_parts":[],"card_faces":[]}
{"id":null,"oracle_id":"ec49dfcf-d16d-4621-af4b-4a6f09043221","name":"Runeclaw Bear","original_set_codes":["M10"],"layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2","loyalty":null,"defense":null,"keywords":[],"produced_mana":null,"colors":["G"],"color_identity":["G"],"color_indicator":null,"games":["paper"],"set":"M10","collector_number":"203","scryfall_uri":null,"all_parts":[],"card_faces":[]}
{"id":null,"oracle_id":"bc71ebf6-2056-41f7-be35-b2e5c34afa99","name":"Plains","original_set_codes":["LEA"],"layout":"normal","mana_cost":"","type_line":"Basic Land — Plains","oracle_text":"({T}: Add {W}.)","power":null,"toughness":null,"loyalty":null,"defense":null,"keywords":[],"produced_mana":["W"],"colors":[],"color_identity":["W"],"color_indicator":null,"games":["paper"],"set":"2ED","collector_number":"284","scryfall_uri":null,"all_parts":[],"card_faces":[]}"#;

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (ROSE, A, ZoneKind::Battlefield),
        (DOCTOR, A, ZoneKind::Hand),
        (BEAR, B, ZoneKind::Hand),
        (ISLAND, A, ZoneKind::Battlefield),
        (ISLAND, A, ZoneKind::Battlefield),
        (PLAINS, A, ZoneKind::Battlefield),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, player, ZoneKind::Library), 5));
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
        MatchId([149; 16]),
        [149; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while game
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
        || game
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .step
            .is_some()
    {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    tap_mana(&mut game, &mut id, A, ISLAND, 2);
    tap_mana(&mut game, &mut id, A, PLAINS, 1);
    (game, id)
}

fn issued_pass(game: &mut MagicEngine, id: &mut u64) {
    let PriorityState::Window { holder, .. } =
        game.state().active_flow_context().unwrap().flow().priority
    else {
        panic!("priority")
    };
    assert!(matches!(
        issued(game, id, holder, &MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
}

#[test]
fn rose_noble_doctor_cast_draws_from_serialized_recipient_roots() {
    let (native, _) = fixture();
    for viewer in [A, B] {
        view_roundtrip_and_root(&native, viewer, "Rose Noble", "before Doctor cast");
        assert!(
            native
                .semantic_reference_graph(viewer)
                .unwrap()
                .visible_other_hands
                .is_empty()
        );
        root(&native, viewer).expect("independent initial root");
    }
    let mut actor = root(&native, A).expect("caster root");
    let mut id = 9000;
    let doctor = object_in(&actor, Some(A), ZoneKind::Hand, DOCTOR);
    let outcome = issued(
        &mut actor,
        &mut id,
        A,
        &MagicCommand::CastSpell { object: doctor },
    );
    match outcome {
        MagicOutcome::Committed(_) => {}
        MagicOutcome::SuspendedPayment(payment) => {
            let command_id = actor.pending_command_id().unwrap();
            issued_payment(&mut actor, &payment, command_id);
        }
        other => panic!("cast: {other:?}"),
    }
    for viewer in [A, B] {
        view_roundtrip_and_root(&actor, viewer, "Rose Noble", "cast trigger on stack");
        assert!(
            actor
                .semantic_reference_graph(viewer)
                .unwrap()
                .visible_other_hands
                .is_empty()
        );
    }
    for viewer in [A, B] {
        let mut branch = root(&actor, viewer).expect("independent trigger root");
        let before_hand = region(&branch, A, ZoneKind::Hand).len();
        let before_library = region(&branch, A, ZoneKind::Library).len();
        let mut branch_id = 10000 + u64::from(viewer.0) * 100;
        issued_pass(&mut branch, &mut branch_id);
        issued_pass(&mut branch, &mut branch_id);
        assert_eq!(region(&branch, A, ZoneKind::Hand).len(), before_hand + 1);
        assert_eq!(
            region(&branch, A, ZoneKind::Library).len(),
            before_library - 1
        );
        for recipient in [A, B] {
            view_roundtrip_and_root(&branch, recipient, "Rose Noble", "draw resolved");
            assert!(
                branch
                    .semantic_reference_graph(recipient)
                    .unwrap()
                    .visible_other_hands
                    .is_empty()
            );
        }
    }
}
