//! A printed spell's land count is evaluated on resolution in both recipient roots.
use crate::common::{finish_payment, pass, submit, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{CounterKindId, ManaKind, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, PuzzleCard,
    PuzzleSetup, Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const DAWN: &str = "13ee85c3-a16a-41ac-bbaa-c7549c700a03";
const LOTUS: &str = "5089ec1a-f881-4d55-af14-5d996171203b";
const RING: &str = "6ad8011d-3471-4369-9d68-b264cc027487";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const STRIP: &str = "d21a89eb-7c5b-459a-acc7-12b20b13bf79";
const SOURCE: &str = include_str!("glistening-sources.jsonl");

fn setup(land_count: usize, removal: bool) -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (DAWN, A, ZoneKind::Hand),
        (LOTUS, A, ZoneKind::Battlefield),
        (RING, A, ZoneKind::Battlefield),
        (ISLAND, B, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n(
        (FOREST, A, ZoneKind::Battlefield),
        land_count,
    ));
    if removal {
        rows.push((STRIP, B, ZoneKind::Battlefield));
    }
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
        MatchId([129; 16]),
        [129; 32],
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
    let lotus = object_in(&game, None, ZoneKind::Battlefield, LOTUS);
    assert!(matches!(
        submit(
            &mut game,
            &mut id,
            A,
            MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source: lotus,
                    ability_ordinal: 0,
                    mana_kind: Some(ManaKind::Green.into()),
                    counters_removed: None,
                    sacrifice: None,
                }
            }
        ),
        MagicOutcome::Committed(_)
    ));
    tap_mana(&mut game, &mut id, A, RING, 1);
    let dawn = object_in(&game, Some(A), ZoneKind::Hand, DAWN);
    let outcome = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: dawn },
    );
    finish_payment(&mut game, &mut id, outcome);
    (game, id)
}

fn remove_one_land(game: &mut MagicEngine, id: &mut u64) {
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    let source = object_in(game, None, ZoneKind::Battlefield, STRIP);
    let target = object_in(game, None, ZoneKind::Battlefield, FOREST);
    let MagicOutcome::Suspended(choice) = submit(
        game,
        id,
        B,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 1,
            },
        },
    ) else {
        panic!("Strip Mine target decision")
    };
    let outcome = submit(
        game,
        id,
        B,
        choice.choose_single(Target::Object(target)).unwrap(),
    );
    finish_payment(game, id, outcome);
    resolve(game, id);
}

fn assert_incubators(game: &MagicEngine, expected: i64) {
    let graph = game.semantic_reference_graph(A).unwrap();
    let island = object_in(game, None, ZoneKind::Battlefield, ISLAND);
    assert_eq!(
        game.current_characteristics(island).unwrap().controller,
        Some(B)
    );
    let forest = game.card_pack().id_for_oracle(FOREST).unwrap();
    assert_eq!(
        graph
            .battlefield
            .iter()
            .filter(|row| row.representation.card_definition() == Some(forest)
                && row.characteristics.controller == Some(A))
            .count(),
        usize::try_from(expected).unwrap(),
        "the controller's land count at resolution"
    );
    let tokens = graph
        .battlefield
        .iter()
        .filter(|row| row.representation.is_token())
        .collect::<Vec<_>>();
    assert_eq!(tokens.len(), 2, "two separately created tokens");
    assert_ne!(tokens[0].handle, tokens[1].handle);
    for token in tokens {
        assert_eq!(token.owner, A);
        assert_eq!(token.characteristics.controller, Some(A));
        assert_eq!(
            token
                .counters
                .get(&CounterKindId(1))
                .map_or(0, |value| value.get()),
            expected
        );
    }
}

#[test]
fn printed_glistening_counts_only_current_controller_lands_in_both_roots() {
    // B's Strip Mine removes one of A's two lands after Dawn is cast. B's
    // surviving Island must not be counted. The second case has no A lands.
    for (lands, removal, expected) in [(2, true, 1), (0, false, 0)] {
        let (game, _) = setup(lands, removal);
        for viewer in [A, B] {
            let mut native = game.clone();
            let mut rebuilt = root(&game, viewer).expect("printed Dawn before resolution");
            let mut native_id = 2000;
            let mut rebuilt_id = 3000;
            for (engine, id) in [
                (&mut native, &mut native_id),
                (&mut rebuilt, &mut rebuilt_id),
            ] {
                if removal {
                    remove_one_land(engine, id);
                }
                resolve(engine, id);
                assert_incubators(engine, expected);
            }
            for recipient in [A, B] {
                assert_eq!(
                    native.semantic_reference_graph(recipient).unwrap(),
                    rebuilt.semantic_reference_graph(recipient).unwrap()
                );
            }
        }
    }
}
