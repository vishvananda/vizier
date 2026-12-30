//! Boreal Outrider checks the mana actually spent on each creature spell.
use crate::common::{issued, issued_payment, pass, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const OUTRIDER: &str = "19ef24b7-25f5-4ae2-b892-3e15ed62d299";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const SNOW_FOREST: &str = "00000000-0000-4000-8000-000000000001";
const SNOW_MOUNTAIN: &str = "00000000-0000-4000-8000-000000000002";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const SOURCES: &str = r#"
{"oracle_id":"19ef24b7-25f5-4ae2-b892-3e15ed62d299","name":"Boreal Outrider","layout":"normal","mana_cost":"{2}{G}","type_line":"Snow Creature — Elf Warrior","oracle_text":"Whenever you cast a creature spell, if {S} of any of that spell's colors was spent to cast it, that creature enters with an additional +1/+1 counter on it. ({S} is mana from a snow source.)","power":"3","toughness":"2","colors":["G"],"color_identity":["G"],"keywords":[],"set":"khm","collector_number":"163"}
{"oracle_id":"14c8f55d-d177-4c25-a931-ebeb9e6062a0","name":"Grizzly Bears","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2","colors":["G"],"color_identity":["G"],"keywords":[],"set":"lea","collector_number":"202"}
{"oracle_id":"00000000-0000-4000-8000-000000000001","name":"Snow-Covered Forest","layout":"normal","mana_cost":"","type_line":"Basic Snow Land — Forest","oracle_text":"({T}: Add {G}.)","colors":[],"color_identity":["G"],"keywords":[],"produced_mana":["G"],"set":"khm","collector_number":"284"}
{"oracle_id":"00000000-0000-4000-8000-000000000002","name":"Snow-Covered Mountain","layout":"normal","mana_cost":"","type_line":"Basic Snow Land — Mountain","oracle_text":"({T}: Add {R}.)","colors":[],"color_identity":["R"],"keywords":[],"produced_mana":["R"],"set":"khm","collector_number":"282"}
{"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)","colors":[],"color_identity":["G"],"keywords":[],"produced_mana":["G"],"set":"2ed","collector_number":"300"}
{"oracle_id":"a3fb7228-e76b-4e96-a40e-20b5fed75685","name":"Mountain","layout":"normal","mana_cost":"","type_line":"Basic Land — Mountain","oracle_text":"({T}: Add {R}.)","colors":[],"color_identity":["R"],"keywords":[],"produced_mana":["R"],"set":"2ed","collector_number":"297"}
"#;

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCES);
    let mut rows = vec![
        (OUTRIDER, A, ZoneKind::Battlefield),
        (BEAR, A, ZoneKind::Hand),
        (BEAR, A, ZoneKind::Hand),
        (SNOW_FOREST, A, ZoneKind::Battlefield),
        (SNOW_MOUNTAIN, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Battlefield),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((FOREST, player, ZoneKind::Library), 4));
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
        MatchId([189; 16]),
        [189; 32],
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
    (game, id)
}

fn roots(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "boreal-outrider", stage);
    }
}

fn cast(game: &mut MagicEngine, id: &mut u64, green: &str, red: &str, triggers: bool) {
    tap_mana(game, id, A, green, 1);
    tap_mana(game, id, A, red, 1);
    let bear = object_in(game, Some(A), ZoneKind::Hand, BEAR);
    let outcome = issued(game, id, A, &MagicCommand::CastSpell { object: bear });
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("expected payment continuation: {outcome:?}");
    };
    roots(game, "payment continuation");
    *id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued_payment(game, &payment, ClientCommandId(*id)),
        MagicOutcome::Committed(_)
    ));
    *id += 1;
    roots(game, "cast spell and trigger");
    if triggers {
        for _ in 0..2 {
            assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
        }
        roots(game, "trigger resolved, spell on stack");
    }
    for _ in 0..2 {
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    roots(game, "creature entered");
}

fn bear_counters(game: &MagicEngine) -> Vec<i64> {
    let flow = game.state().active_flow_context().unwrap();
    let definition = game.card_pack().id_for_oracle(BEAR).unwrap();
    let mut counts: Vec<_> = flow
        .objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
        .unwrap()
        .iter()
        .filter_map(|id| {
            let object = flow
                .objects()
                .find(|(candidate, _)| candidate == id)
                .unwrap()
                .1;
            (object
                .representation
                .card_like()
                .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                == Some(definition))
            .then(|| object.counters.values().map(|value| value.get()).sum())
        })
        .collect();
    counts.sort_unstable();
    counts
}

fn assert_roots(game: &MagicEngine, expected: &[i64]) {
    assert_eq!(bear_counters(game), expected);
    for viewer in [A, B] {
        let copy = root(game, viewer).expect("independent recipient root");
        assert_eq!(bear_counters(&copy), expected, "viewer {viewer:?}");
    }
}

#[test]
fn printed_boreal_outrider_tracks_snow_color_per_spell_in_recipient_roots() {
    let (mut positive, mut id) = fixture();
    roots(&positive, "initial");
    cast(&mut positive, &mut id, SNOW_FOREST, MOUNTAIN, true);
    assert_roots(&positive, &[1]);
    // Earlier qualifying payment must not be inherited by the next spell.
    cast(&mut positive, &mut id, FOREST, MOUNTAIN, false);
    assert_roots(&positive, &[0, 1]);

    let (mut wrong_color, mut id) = fixture();
    cast(&mut wrong_color, &mut id, FOREST, SNOW_MOUNTAIN, false);
    assert_roots(&wrong_color, &[0]);
    let (mut nonsnow, mut id) = fixture();
    cast(&mut nonsnow, &mut id, FOREST, MOUNTAIN, false);
    assert_roots(&nonsnow, &[0]);
}
