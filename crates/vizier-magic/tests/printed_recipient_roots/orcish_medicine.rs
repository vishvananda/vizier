//! The two decisions share one resolving spell, including in a recipient root.
use crate::common::{issued, issued_payment, pass, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{DecisionValue, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SimulationError, Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SPELL: &str = "2f9a5e7c-f463-4773-bf67-a07339ce9b5d";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const AUTOMATON: &str = "d50b1d2e-1825-432a-ab73-068fdc356f50";
const OUTCAST: &str = "a61ef0cc-1da9-49f9-b0dc-01cf9f6205be";

fn fixture(armies: usize) -> MagicEngine {
    let pack = wire_pack(include_str!("orcish_medicine.jsonl"));
    let mut rows = vec![
        (SPELL, A, ZoneKind::Hand),
        (SWAMP, A, ZoneKind::Battlefield),
        (SWAMP, A, ZoneKind::Battlefield),
        (BEAR, B, ZoneKind::Battlefield),
    ];
    for army in [AUTOMATON, OUTCAST].into_iter().take(armies) {
        rows.push((army, A, ZoneKind::Battlefield));
    }
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, player, ZoneKind::Library), 4));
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
        [91; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        turn.phase != PhaseKind::PrecombatMain || turn.step.is_some()
    } {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    game
}

fn permanent(game: &MagicEngine, oracle: &str) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, oracle)
}

fn observer(game: &MagicEngine) {
    match root(game, B) {
        Err(SimulationError::IncompleteKnowledge) => {}
        Ok(copy) => {
            if let Some(value) = copy.pending_value_decision() {
                assert_eq!(value.authority, A);
            }
            if let Some(group) = copy.pending_object_group_decision() {
                assert_eq!(group.authority, A);
            }
            if let Some(target) = copy.pending_target_decision() {
                assert_eq!(target.authority, A);
            }
        }
        Err(error) => panic!("unexpected observer root error {error:?}"),
    }
}

fn on_stack(mut game: MagicEngine) -> MagicEngine {
    let mut id = 100;
    tap_mana(&mut game, &mut id, A, SWAMP, 2);
    let object = object_in(&game, Some(A), ZoneKind::Hand, SPELL);
    assert!(matches!(
        issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object }),
        MagicOutcome::Suspended(_)
    ));
    observer(&game);
    let mut game = root(&game, A).expect("target root");
    let target = game.pending_target_decision().unwrap();
    assert_eq!(target.authority, A);
    assert!(target.choose_single(Target::Player(B)).is_none());
    let land = permanent(&game, SWAMP);
    assert!(target.choose_single(Target::Object(land)).is_none());
    let bear = permanent(&game, BEAR);
    let answer = target.choose_single(Target::Object(bear)).unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    let outcome = issued(&mut game, &mut id, A, &answer);
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        let command_id = game.pending_command_id().expect("payment command");
        let result = issued_payment(&mut game, &payment, command_id);
        assert!(matches!(result, MagicOutcome::Committed(_)));
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)));
    }
    game
}

fn check_grant(game: &MagicEngine, branch: u16) {
    let bear = game.current_characteristics(permanent(game, BEAR)).unwrap();
    let keywords = &game.card_pack().catalog().registries.keywords;
    for (name, expected) in [("Lifelink", branch == 0), ("Indestructible", branch == 1)] {
        let keyword = keywords.id_for(name).unwrap();
        assert_eq!(bear.keywords.contains(&keyword), expected, "{name}");
    }
}

fn check_result(game: &MagicEngine, branch: u16, armies: usize) {
    check_grant(game, branch);
    object_in(game, Some(A), ZoneKind::Graveyard, SPELL);
    let flow = game.state().active_flow_context().unwrap();
    let battlefield = flow.location(ZoneKind::Battlefield, None).unwrap();
    let field = flow.objects_in(battlefield).unwrap();
    assert_eq!(field.len(), 3 + armies.max(1));
    let types = &game.card_pack().catalog().registries.subtypes;
    let army = types.id_for("Army").unwrap();
    let orc = types.id_for("Orc").unwrap();
    let mut powers = Vec::new();
    for object in field {
        let current = game.current_characteristics(*object).unwrap();
        if current.type_line.subtypes.contains(&army) {
            assert_eq!(current.controller, Some(A));
            assert!(current.type_line.subtypes.contains(&orc));
            if armies == 0 {
                assert!(
                    current
                        .colors
                        .contains(vizier_content_magic::ManaColor::Black)
                );
                assert_eq!(current.colors.bits().count_ones(), 1);
            }
            let power = current.power.unwrap().get();
            assert_eq!(current.toughness.unwrap().get(), power);
            powers.push(power);
        }
    }
    powers.sort_unstable();
    assert_eq!(powers, [vec![1], vec![2], vec![1, 2]][armies]);
    if armies == 2 {
        let outcast = permanent(game, OUTCAST);
        let selected = game.current_characteristics(outcast).unwrap();
        assert_eq!(selected.power.unwrap().get(), 2);
    }
}

fn resolve(mut game: MagicEngine, armies: usize, branch: u16) {
    let mut id = 500;
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    // A pass can commit the start of resolution and leave a decision open.
    let outcome = pass(&mut game, &mut id);
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
        ),
        "keyword choice: {outcome:?}"
    );
    assert!(game.pending_value_decision().is_some());
    observer(&game);
    let mut game = root(&game, A).expect("keyword root");
    let choice = game.pending_value_decision().unwrap();
    assert_eq!(choice.authority, A);
    assert_eq!(
        choice.candidates,
        [DecisionValue::VoteOption(0), DecisionValue::VoteOption(1)]
    );
    let answer = MagicCommand::ChooseValue {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        value: DecisionValue::VoteOption(branch),
    };
    let mut id = game.pending_command_id().unwrap().0;
    let result = issued(&mut game, &mut id, A, &answer);
    if armies == 0 {
        assert!(matches!(result, MagicOutcome::Committed(_)));
    } else {
        assert!(
            matches!(
                result,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
            ),
            "Army choice: {result:?}"
        );
        assert!(game.pending_object_group_decision().is_some());
        observer(&game);
        game = root(&game, A).expect("Army root after keyword answer");
        let group = game.pending_object_group_decision().unwrap();
        assert_eq!((group.authority, group.minimum, group.maximum), (A, 1, 1));
        assert_eq!(group.candidates.len(), armies);
        assert!(group.choose(Vec::new()).is_none());
        assert!(group.choose(vec![permanent(&game, BEAR)]).is_none());
        let first = permanent(&game, AUTOMATON);
        assert!(group.candidates.contains(&first));
        let chosen = if armies == 1 {
            first
        } else {
            permanent(&game, OUTCAST)
        };
        let command = group.choose(vec![chosen]).unwrap();
        id = game.pending_command_id().unwrap().0;
        assert!(matches!(
            issued(&mut game, &mut id, A, &command),
            MagicOutcome::Committed(_)
        ));
    }
    assert!(game.open_decision().is_none());
    check_result(&game, branch, armies);
    for viewer in [A, B] {
        check_result(&root(&game, viewer).unwrap(), branch, armies);
    }
}

#[test]
fn listed_keyword_and_army_resume_from_both_recipient_roots() {
    for armies in 0..=2 {
        let game = fixture(armies);
        for (viewer, branch) in [(A, 0), (B, 1)] {
            let cast = on_stack(root(&game, viewer).expect("initial root"));
            resolve(root(&cast, viewer).expect("stack root"), armies, branch);
        }
    }
}
