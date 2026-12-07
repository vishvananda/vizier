//! The Planet's paid threshold mana ability across independent recipient roots.
use crate::common::{pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{ManaKind, ObjectReference, ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, CommandRejection, MagicCommand, MagicEngine, MagicOutcome,
    ManaAbilityActivation, ManaPaymentChoice, PuzzleCard, PuzzleSetup,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const PLANET: &str = "df08ac72-010f-42f8-beb3-6d645c638e1e";
const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const CADET: &str = "39780477-01ba-40c6-8fe6-2178efb10b92";
const BAUBLE: &str = "17dbbca3-ac1c-4d4e-9618-3e66ac3ccd24";
const ORNITHOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const SOURCES: &str = include_str!("uthros-sources.jsonl");

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCES);
    let mut rows = vec![
        (PLANET, A, ZoneKind::Battlefield),
        (BAUBLE, A, ZoneKind::Battlefield),
        (ORNITHOPTER, A, ZoneKind::Battlefield),
        (ISLAND, A, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((GIANT, A, ZoneKind::Battlefield), 3));
    rows.extend(std::iter::repeat_n((CADET, A, ZoneKind::Battlefield), 3));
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
        MatchId([161; 16]),
        [161; 32],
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

fn ready_pilot(game: &MagicEngine, oracle: &str) -> ObjectId {
    let definition = game.card_pack().id_for_oracle(oracle).unwrap();
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
        .unwrap()
        .iter()
        .copied()
        .find(|id| {
            flow.objects().any(|(object, state)| {
                object == *id
                    && matches!(&state.role, ObjectRole::Permanent(permanent) if !permanent.tapped)
                    && state
                        .representation
                        .card_like()
                        .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                        == Some(definition)
            })
        })
        .expect("untapped pilot")
}

fn station(game: &mut MagicEngine, id: &mut u64, pilot_oracle: &str) {
    let source = object_in(game, None, ZoneKind::Battlefield, PLANET);
    let pilot = ready_pilot(game, pilot_oracle);
    let MagicOutcome::SuspendedPayment(payment) = submit(
        game,
        id,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 2,
            },
        },
    ) else {
        panic!("Station must ask for its creature tap")
    };
    let result = submit(
        game,
        id,
        A,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![pilot],
            },
        },
    );
    assert!(
        matches!(result, MagicOutcome::Committed(_)),
        "Station payment: {result:?}"
    );
    resolve(game, id);
}

fn planet_counter(game: &MagicEngine, planet: ObjectId) -> i64 {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects()
        .find(|(id, _)| *id == planet)
        .unwrap()
        .1
        .counters
        .values()
        .map(|count| count.get())
        .sum()
}

fn counted_mana(source: ObjectId) -> MagicCommand {
    MagicCommand::ActivateManaAbility {
        activation: ManaAbilityActivation {
            source,
            ability_ordinal: 3,
            mana_kind: None,
            counters_removed: None,
            sacrifice: None,
        },
    }
}

fn assert_land_not_creature(game: &MagicEngine, planet: ObjectId) {
    let current = game.current_characteristics(planet).unwrap();
    let types = &game.card_pack().catalog().registries.card_types;
    assert!(
        current
            .type_line
            .card_types
            .contains(&types.id_for("Land").unwrap())
    );
    assert!(
        !current
            .type_line
            .card_types
            .contains(&types.id_for("Creature").unwrap())
    );
    assert_eq!(current.power, None);
    assert_eq!(current.toughness, None);
}

#[test]
fn uthros_paid_station_threshold_survives_independent_recipient_roots() {
    let (mut game, mut id) = fixture();
    for _ in 0..3 {
        station(&mut game, &mut id, GIANT);
    }
    for _ in 0..2 {
        station(&mut game, &mut id, CADET);
    }
    let planet = object_in(&game, None, ZoneKind::Battlefield, PLANET);
    assert_eq!(planet_counter(&game, planet), 11);
    assert_land_not_creature(&game, planet);
    tap_mana(&mut game, &mut id, A, ISLAND, 1);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "uthros", "eleven-charge");
        let mut below = root(&game, viewer).expect("eleven-charge root");
        let planet = object_in(&below, None, ZoneKind::Battlefield, PLANET);
        let mut branch = 4000 + u64::from(viewer.0) * 100;
        let result = submit(&mut below, &mut branch, A, counted_mana(planet));
        assert!(
            matches!(
                result,
                MagicOutcome::Rejected(CommandRejection::ManaSourceUnavailable)
            ),
            "threshold must be absent: {result:?}"
        );
        assert_eq!(planet_counter(&below, planet), 11);
        assert_land_not_creature(&below, planet);
    }
    station(&mut game, &mut id, CADET);
    let planet = object_in(&game, None, ZoneKind::Battlefield, PLANET);
    assert_eq!(planet_counter(&game, planet), 12);
    assert_land_not_creature(&game, planet);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "uthros", "twelve-charge");
        let mut above = root(&game, viewer).expect("twelve-charge root");
        let planet = object_in(&above, None, ZoneKind::Battlefield, PLANET);
        let mut branch = 5000 + u64::from(viewer.0) * 100;
        let outcome = submit(&mut above, &mut branch, A, counted_mana(planet));
        let MagicOutcome::SuspendedPayment(payment) = outcome else {
            panic!("printed blue cost: {outcome:?}")
        };
        view_roundtrip_and_root(&above, A, "uthros", "blue-payment");
        view_roundtrip_and_root(&above, B, "uthros", "blue-payment");
        let mut payer = root(&above, A).expect("payer payment root");
        let pending = payer.pending_payment().expect("restored payment");
        assert_eq!(pending.player, A);
        let mut payment_id = payer.pending_command_id().unwrap().0;
        let outcome = submit(
            &mut payer,
            &mut payment_id,
            A,
            MagicCommand::ChoosePayment {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            },
        );
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "blue payment: {outcome:?}"
        );
        let planet = object_in(&payer, None, ZoneKind::Battlefield, PLANET);
        assert_land_not_creature(&payer, planet);
        let flow = payer.state().active_flow_context().unwrap();
        let permanent = flow.objects().find(|(id, _)| *id == planet).unwrap().1;
        assert!(matches!(&permanent.role, ObjectRole::Permanent(permanent) if permanent.tapped));
        let mana = &payer.state().root_instance().players[&A].mana;
        assert_eq!(mana.iter().map(|unit| unit.amount.get()).sum::<i64>(), 2);
        assert!(mana.iter().all(
            |unit| unit.kind == ManaKind::Blue && unit.source == ObjectReference::Live(planet)
        ));
        let _ = payment;
    }
}
