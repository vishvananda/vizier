//! Printed Investigate, opponent-only snapshot, and suspicion clearance through both roots.
use crate::common::{finish_payment, pass, region, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, SUSPECTED_DESIGNATION, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ELIMINATE: &str = "c78d4cec-6764-4cce-96d2-a2d85a57b218";
const OFFENDER: &str = "4d1885d1-212e-47ae-865f-e6dc4148ddf2";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

fn offender(game: &MagicEngine, player: PlayerId) -> ObjectId {
    let definition = game.card_pack().id_for_oracle(OFFENDER).unwrap();
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Battlefield, None).unwrap()).unwrap().iter().copied().find(|id| {
        let row = flow.objects().find(|(object, _)| object == id).unwrap().1;
        row.representation.card_like().and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition) == Some(definition)
            && matches!(&row.role, ObjectRole::Permanent(permanent) if permanent.base_controller == player)
    }).expect("controlled printed Repeat Offender")
}

fn suspected(game: &MagicEngine, object: ObjectId) -> bool {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects()
        .find(|(id, _)| *id == object)
        .unwrap()
        .1
        .designations
        .iter()
        .any(|row| row.kind == SUSPECTED_DESIGNATION)
}

fn activate_offender(game: &mut MagicEngine, id: &mut u64, player: PlayerId) {
    let source = offender(game, player);
    let outcome = submit(
        game,
        id,
        player,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
    finish_payment(game, id, outcome);
    resolve(game, id);
}

fn clue_count(game: &MagicEngine) -> usize {
    let clue = game
        .card_pack()
        .catalog()
        .registries
        .subtypes
        .id_for("Clue")
        .unwrap();
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Battlefield, None).unwrap()).unwrap().iter().filter(|id| {
        let row = flow.objects().find(|(object, _)| object == *id).unwrap().1;
        row.is_token() && matches!(&row.role, ObjectRole::Permanent(permanent) if permanent.base_controller == A)
            && game.current_characteristics(**id).unwrap().type_line.subtypes.contains(&clue)
    }).count()
}

fn held_spell() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("eliminate-sources.jsonl"));
    let mut rows = vec![
        (ELIMINATE, A, ZoneKind::Hand),
        (OFFENDER, A, ZoneKind::Battlefield),
        (OFFENDER, B, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((SWAMP, A, ZoneKind::Battlefield), 6));
    rows.extend(std::iter::repeat_n((SWAMP, B, ZoneKind::Battlefield), 3));
    rows.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Battlefield), 2));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((ISLAND, player, ZoneKind::Library), 4));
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
        MatchId([181; 16]),
        [181; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..20 {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    tap_mana(&mut game, &mut id, A, SWAMP, 3);
    activate_offender(&mut game, &mut id, A);
    assert!(suspected(&game, offender(&game, A)));
    // Pass A's priority so B can pay its own independent printed activation.
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    tap_mana(&mut game, &mut id, B, SWAMP, 3);
    activate_offender(&mut game, &mut id, B);
    assert!(suspected(&game, offender(&game, B)));
    tap_mana(&mut game, &mut id, A, ISLAND, 2);
    let spell = object_in(&game, Some(A), ZoneKind::Hand, ELIMINATE);
    let outcome = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: spell },
    );
    finish_payment(&mut game, &mut id, outcome);
    (game, id)
}

#[test]
fn printed_eliminate_snapshot_suspicion_and_clue_survive_both_roots() {
    let (game, _) = held_spell();
    assert_eq!(clue_count(&game), 0);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "eliminate", "held printed spell");
        let mut branch = root(&game, viewer).expect("independent root before printed spell");
        let mut id = 6000 + u64::from(viewer.0) * 100;
        let friendly = offender(&branch, A);
        let enemy = offender(&branch, B);
        assert!(suspected(&branch, friendly));
        assert!(suspected(&branch, enemy));
        assert_eq!(
            branch
                .current_characteristics(enemy)
                .unwrap()
                .power
                .unwrap()
                .get(),
            2
        );
        resolve(&mut branch, &mut id);
        assert_eq!(clue_count(&branch), 1);
        assert!(
            suspected(&branch, friendly),
            "own creature remains suspected"
        );
        assert!(!suspected(&branch, enemy), "opponent creature is cleared");
        assert_eq!(
            branch
                .current_characteristics(friendly)
                .unwrap()
                .power
                .unwrap()
                .get(),
            2
        );
        assert_eq!(
            branch
                .current_characteristics(enemy)
                .unwrap()
                .power
                .unwrap()
                .get(),
            0
        );
        assert_eq!(
            branch
                .current_characteristics(enemy)
                .unwrap()
                .toughness
                .unwrap()
                .get(),
            1
        );
        assert_eq!(
            region(&branch, A, ZoneKind::Graveyard).len(),
            1,
            "printed instant resolved"
        );
        // Reconstruct again from the resolved position, including the created
        // Clue and the active snapshot effect, before opening another payment.
        view_roundtrip_and_root(&branch, viewer, "eliminate", "resolved snapshot");
        let mut branch = root(&branch, viewer).expect("independent root after printed spell");
        let friendly = offender(&branch, A);
        let enemy = offender(&branch, B);
        assert_eq!(clue_count(&branch), 1);
        assert!(suspected(&branch, friendly));
        assert!(!suspected(&branch, enemy));
        assert_eq!(
            branch
                .current_characteristics(enemy)
                .unwrap()
                .power
                .unwrap()
                .get(),
            0
        );
        // A second paid activation is the matched control: it adds a counter
        // only if the friendly creature retained its suspected status.
        tap_mana(&mut branch, &mut id, A, SWAMP, 3);
        activate_offender(&mut branch, &mut id, A);
        assert!(suspected(&branch, friendly));
        assert_eq!(
            branch
                .current_characteristics(friendly)
                .unwrap()
                .power
                .unwrap()
                .get(),
            3
        );
    }
}
