//! Takeno's printed static ability in independent recipient roots.
use crate::common::{issued, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, PriorityState, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const TAKENO: &str = "f995e0cc-b2bd-41c3-8c08-c8873312cebe";
const ONE: &str = "00000000-0000-4000-8000-000000001481";
const TWO: &str = "00000000-0000-4000-8000-000000001482";
const ZERO: &str = "00000000-0000-4000-8000-000000001483";
const OTHER: &str = "00000000-0000-4000-8000-000000001484";
const ENEMY: &str = "00000000-0000-4000-8000-000000001485";

// The Takeno row is the assigned CHK printing. The other rows are controls
// with distinct identities so that both ownership and subtype can be checked.
const SOURCE: &str = r#"{"id":null,"oracle_id":"f995e0cc-b2bd-41c3-8c08-c8873312cebe","name":"Takeno, Samurai General","original_set_codes":[],"layout":"normal","mana_cost":"{5}{W}","type_line":"Legendary Creature — Human Samurai","oracle_text":"Bushido 2 (Whenever this creature blocks or becomes blocked, it gets +2/+2 until end of turn.)\nEach other Samurai creature you control gets +1/+1 for each point of bushido it has.","power":"3","toughness":"3","loyalty":null,"defense":null,"keywords":["Bushido"],"produced_mana":null,"colors":["W"],"color_identity":["W"],"color_indicator":null,"games":["paper"],"set":"CHK","collector_number":"46","scryfall_uri":null,"all_parts":[],"card_faces":[]}
{"id":null,"oracle_id":"00000000-0000-4000-8000-000000001481","name":"One Bushido Control","original_set_codes":[],"layout":"normal","mana_cost":"{1}{W}","type_line":"Creature — Human Samurai","oracle_text":"Bushido 1","power":"2","toughness":"2","loyalty":null,"defense":null,"keywords":["Bushido"],"produced_mana":null,"colors":["W"],"color_identity":["W"],"color_indicator":null,"games":["paper"],"set":"TST","collector_number":"1","scryfall_uri":null,"all_parts":[],"card_faces":[]}
{"id":null,"oracle_id":"00000000-0000-4000-8000-000000001482","name":"Two Bushido Control","original_set_codes":[],"layout":"normal","mana_cost":"{1}{W}","type_line":"Creature — Human Samurai","oracle_text":"Bushido 2","power":"2","toughness":"2","loyalty":null,"defense":null,"keywords":["Bushido"],"produced_mana":null,"colors":["W"],"color_identity":["W"],"color_indicator":null,"games":["paper"],"set":"TST","collector_number":"2","scryfall_uri":null,"all_parts":[],"card_faces":[]}
{"id":null,"oracle_id":"00000000-0000-4000-8000-000000001483","name":"No Bushido Control","original_set_codes":[],"layout":"normal","mana_cost":"{1}{W}","type_line":"Creature — Human Samurai","oracle_text":"","power":"2","toughness":"2","loyalty":null,"defense":null,"keywords":[],"produced_mana":null,"colors":["W"],"color_identity":["W"],"color_indicator":null,"games":["paper"],"set":"TST","collector_number":"3","scryfall_uri":null,"all_parts":[],"card_faces":[]}
{"id":null,"oracle_id":"00000000-0000-4000-8000-000000001484","name":"Non Samurai Control","original_set_codes":[],"layout":"normal","mana_cost":"{1}{W}","type_line":"Creature — Human Soldier","oracle_text":"Bushido 2","power":"2","toughness":"2","loyalty":null,"defense":null,"keywords":["Bushido"],"produced_mana":null,"colors":["W"],"color_identity":["W"],"color_indicator":null,"games":["paper"],"set":"TST","collector_number":"4","scryfall_uri":null,"all_parts":[],"card_faces":[]}
{"id":null,"oracle_id":"00000000-0000-4000-8000-000000001485","name":"Opposing Samurai Control","original_set_codes":[],"layout":"normal","mana_cost":"{1}{W}","type_line":"Creature — Human Samurai","oracle_text":"Bushido 2","power":"2","toughness":"2","loyalty":null,"defense":null,"keywords":["Bushido"],"produced_mana":null,"colors":["W"],"color_identity":["W"],"color_indicator":null,"games":["paper"],"set":"TST","collector_number":"5","scryfall_uri":null,"all_parts":[],"card_faces":[]}"#;

fn fixture() -> MagicEngine {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (TAKENO, A),
        (ONE, A),
        (TWO, A),
        (ZERO, A),
        (OTHER, A),
        (ENEMY, B),
    ];
    // Keep both players alive while advancing through the opening draw.
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((ZERO, player), 4));
    }
    let cards = rows
        .into_iter()
        .enumerate()
        .map(|(index, (oracle, owner))| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone: if index < 6 {
                ZoneKind::Battlefield
            } else {
                ZoneKind::Library
            },
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    MagicEngine::new_puzzle(
        MatchId([145; 16]),
        [145; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn assert_stats(game: &MagicEngine) {
    for (oracle, expected) in [
        (TAKENO, (3, 3)),
        (ONE, (3, 3)),
        (TWO, (4, 4)),
        (ZERO, (2, 2)),
        (OTHER, (2, 2)),
        (ENEMY, (2, 2)),
    ] {
        let object = object_in(game, None, ZoneKind::Battlefield, oracle);
        let current = game.current_characteristics(object).unwrap();
        assert_eq!(
            (
                current.power.unwrap().get(),
                current.toughness.unwrap().get()
            ),
            expected,
            "{oracle}"
        );
    }
}

fn check_roots(game: &MagicEngine, stage: &str) {
    assert_stats(game);
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "takeno-samurai-general", stage);
        let branch = root(game, viewer).expect("independent recipient root");
        assert_stats(&branch);
    }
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
fn printed_takeno_bushido_values_and_exclusions_in_recipient_roots() {
    let mut game = fixture();
    let mut id = 1;
    for _ in 0..20 {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            break;
        }
        issued_pass(&mut game, &mut id);
    }
    let turn = &game.state().active_flow_context().unwrap().flow().turn;
    assert_eq!(turn.phase, PhaseKind::PrecombatMain);
    assert!(turn.step.is_none());
    check_roots(&game, "main phase");
    for viewer in [A, B] {
        let mut branch = root(&game, viewer).expect("independent root for issued commands");
        let mut branch_id = 1000 + u64::from(viewer.0) * 100;
        issued_pass(&mut branch, &mut branch_id);
        check_roots(&branch, "after issued pass");
    }
    assert_stats(&game);
}
