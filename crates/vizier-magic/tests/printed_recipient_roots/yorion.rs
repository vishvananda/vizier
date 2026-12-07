//! Printed Yorion's public selection and delayed return across recipient roots.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const YORION: &str = "e15504a7-2b67-4185-b916-172145f10b19";
const MAGIC: &str = "cd0d7141-46d2-4aa3-bc77-6b3b4513803e";
const BEAR: &str = "ec49dfcf-d16d-4621-af4b-4a6f09043221";
const CAT: &str = "c623bc4b-7fc1-4bc1-84e9-71c301dd402f";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

fn pending() -> MagicEngine {
    let pack = wire_pack(include_str!("yorion-sources.jsonl"));
    let mut rows = vec![
        (YORION, A, ZoneKind::Hand),
        (MAGIC, A, ZoneKind::Hand),
        (BEAR, A, ZoneKind::Battlefield),
        (CAT, B, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Battlefield), 9));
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
        MatchId([176; 16]),
        [176; 32],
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
    {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    tap_mana(&mut game, &mut id, A, ISLAND, 4);
    let magic = object_in(&game, Some(A), ZoneKind::Hand, MAGIC);
    let cat = object_in(&game, None, ZoneKind::Battlefield, CAT);
    let MagicOutcome::Suspended(choice) = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: magic },
    ) else {
        panic!("Control Magic target")
    };
    let payment = submit(
        &mut game,
        &mut id,
        A,
        choice.choose_single(Target::Object(cat)).unwrap(),
    );
    finish_payment(&mut game, &mut id, payment);
    resolve(&mut game, &mut id);
    assert_eq!(
        game.current_characteristics(cat).unwrap().controller,
        Some(A)
    );
    tap_mana(&mut game, &mut id, A, ISLAND, 5);
    let yorion = object_in(&game, Some(A), ZoneKind::Hand, YORION);
    let payment = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: yorion },
    );
    finish_payment(&mut game, &mut id, payment);
    resolve(&mut game, &mut id);
    for _ in 0..10 {
        if game.pending_object_group_decision().is_some() {
            return game;
        }
        let _ = pass(&mut game, &mut id);
    }
    panic!("Yorion selection not offered")
}

#[test]
fn printed_yorion_selected_exile_and_delayed_return_rebuilds() {
    let game = pending();
    let bear = object_in(&game, None, ZoneKind::Battlefield, BEAR);
    let stolen = object_in(&game, None, ZoneKind::Battlefield, CAT);
    let island = object_in(&game, None, ZoneKind::Battlefield, ISLAND);
    let yorion = object_in(&game, None, ZoneKind::Battlefield, YORION);
    let choice = game.pending_object_group_decision().unwrap();
    assert_eq!(choice.player, A);
    assert_eq!(choice.minimum, 0);
    assert!(choice.candidates.contains(&bear));
    assert!(
        !choice.candidates.contains(&stolen),
        "controlled but not owned"
    );
    assert!(!choice.candidates.contains(&island), "land");
    assert!(!choice.candidates.contains(&yorion), "source");
    for player in [A, B] {
        view_roundtrip_and_root(&game, player, "Yorion", "selected exile choice");
    }
    let mut chooser = root(&game, A).expect("chooser root");
    let stolen = object_in(&chooser, None, ZoneKind::Battlefield, CAT);
    let choice = chooser.pending_object_group_decision().unwrap();
    let bear = object_in(&chooser, None, ZoneKind::Battlefield, BEAR);
    let command = choice.choose(vec![bear]).unwrap();
    let mut id = chooser.pending_command_id().unwrap().0;
    let outcome = submit(&mut chooser, &mut id, A, command);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let exiled = object_in(&chooser, None, ZoneKind::Exile, BEAR);
    assert_ne!(exiled, bear, "exile creates a new incarnation");
    for player in [A, B] {
        root(&chooser, player).expect("root after exile");
    }
    for _ in 0..40 {
        let flow = chooser.state().active_flow_context().unwrap();
        let battlefield = flow
            .objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
            .unwrap();
        if battlefield.iter().any(|object| {
            *object != bear
                && *object != exiled
                && chooser.current_characteristics(*object).ok().and_then(|_| {
                    flow.objects()
                        .find(|(id, _)| id == object)
                        .and_then(|(_, row)| row.representation.card_like())
                        .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                }) == chooser.card_pack().id_for_oracle(BEAR)
        }) {
            break;
        }
        if flow.flow().turn.step == Some(StepKind::DeclareAttackers)
            && flow.flow().priority == PriorityState::Unavailable
        {
            let attacker = flow.flow().turn.player.active().unwrap();
            let skipped = submit(
                &mut chooser,
                &mut id,
                attacker,
                MagicCommand::DeclareAttackers {
                    attackers: Vec::new(),
                    defender: if attacker == A { B } else { A },
                    bands: Vec::new(),
                    attacker_defenders: Vec::new(),
                },
            );
            assert!(
                matches!(skipped, MagicOutcome::Committed(_)),
                "advance past combat: {skipped:?}"
            );
            continue;
        }
        assert!(
            matches!(flow.flow().priority, PriorityState::Window { .. }),
            "advance after Yorion exile: {:?}, turn {:?}, active stack {:?}, object group {:?}",
            flow.flow().priority,
            flow.flow().turn,
            chooser.project(A).stack,
            chooser.pending_object_group_decision(),
        );
        let progressed = pass(&mut chooser, &mut id);
        assert!(
            matches!(progressed, MagicOutcome::Committed(_)),
            "advance after Yorion exile: {progressed:?}"
        );
    }
    assert_eq!(
        chooser
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .step,
        Some(StepKind::End),
        "the linked card returns during the next end step",
    );
    let returned = object_in(&chooser, None, ZoneKind::Battlefield, BEAR);
    assert_ne!(returned, bear);
    assert_ne!(returned, exiled);
    assert_eq!(
        chooser
            .current_characteristics(returned)
            .unwrap()
            .controller,
        Some(A)
    );
    assert_eq!(
        chooser.current_characteristics(stolen).unwrap().controller,
        Some(A)
    );
    for player in [A, B] {
        let restored = root(&chooser, player).expect("root after return");
        assert_eq!(
            restored
                .current_characteristics(object_in(&restored, None, ZoneKind::Battlefield, BEAR))
                .unwrap()
                .controller,
            Some(A)
        );
    }
}

#[test]
fn printed_yorion_79_card_companion_declaration_is_rejected_at_setup() {
    use vizier_core::Hash256;
    use vizier_magic_wire::{
        CompanionSelection, PinnedMatchDecks, PinnedMatchScenario, SetupError,
    };
    let pack = wire_pack(include_str!("yorion-sources.jsonl"));
    let island = pack.id_for_oracle(ISLAND).unwrap();
    let yorion = pack.id_for_oracle(YORION).unwrap();
    let scenario = PinnedMatchScenario {
        opening_ante: None,
        opening_hand: 1,
        starting_life: [20, 20],
        ante: false,
        opening_permanents: vec![],
    };
    let companion = CompanionSelection {
        choices: vec![(A, 0)],
        minimum_deck_size: 60,
    };
    let decks = |count| PinnedMatchDecks {
        main: [(A, vec![island; count]), (B, vec![island; 60])],
        sideboards: [(A, vec![yorion]), (B, vec![])],
    };
    assert!(matches!(
        MagicEngine::new_shuffled_pinned_companion_scenario(
            MatchId([177; 16]),
            [177; 32],
            pack.clone(),
            decks(79),
            &scenario,
            &companion,
            Hash256::ZERO,
        ),
        Err(SetupError::InvalidCompanion)
    ));
    assert!(
        MagicEngine::new_shuffled_pinned_companion_scenario(
            MatchId([178; 16]),
            [178; 32],
            pack,
            decks(80),
            &scenario,
            &companion,
            Hash256::ZERO,
        )
        .is_ok()
    );
}
