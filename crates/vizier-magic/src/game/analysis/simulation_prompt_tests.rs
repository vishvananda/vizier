//! Every production prompt a puzzle reaches is a search action.
use std::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::state::{GameInt, PhaseKind, StepKind, ZoneKind};
use crate::{PuzzleCard, PuzzleSetup};
use vizier_core::MatchId;

const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const FIREBALL: &str = "aa7714b0-2bfb-458a-8ebf-37ec2c53383e";
const PYROTECHNICS: &str = "794b9ddf-1660-441f-9cc2-a0f5d4d0cf22";
const ATOG: &str = "3095f2cf-05c3-4381-929f-c526b6fc30a7";
const ORNITHOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
const SOL_RING: &str = "6ad8011d-3471-4369-9d68-b264cc027487";
const CRAW_WURM: &str = "6a462a69-3e42-41de-a3aa-a488d9f38d69";
const LURE: &str = "7a7425ba-4478-4bc4-855f-abf947ea4fa2";
const HILL_GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const WALL_OF_WOOD: &str = "aa5e6894-8c97-46f8-a0fd-07c6db51e9a7";
const ASHNODS_ALTAR: &str = "4d18bcba-a346-445e-a182-6cc30b7e066d";
const SU_CHI: &str = "9a28d53e-c789-47de-8f3e-a251843ac596";

struct Card {
    oracle: &'static str,
    owner: u32,
    zone: ZoneKind,
    attached_to: Option<usize>,
}

fn on(oracle: &'static str, owner: u32) -> Card {
    Card {
        oracle,
        owner,
        zone: ZoneKind::Battlefield,
        attached_to: None,
    }
}

fn held(oracle: &'static str, owner: u32) -> Card {
    Card {
        oracle,
        owner,
        zone: ZoneKind::Hand,
        attached_to: None,
    }
}

fn puzzle(cards: &[Card], life: [i64; 2]) -> MagicEngine {
    let pack = crate::game::test_support::supported_playtest_pack();
    let setup = PuzzleSetup {
        life,
        cards: cards
            .iter()
            .map(|card| PuzzleCard {
                definition: pack.id_for_oracle(card.oracle).unwrap(),
                owner: PlayerId(card.owner),
                zone: card.zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: card.attached_to,
            })
            .collect(),
    };
    MagicEngine::new_puzzle(MatchId([65; 16]), [66; 32], pack, &setup).unwrap()
}

fn position(engine: MagicEngine) -> HypotheticalPosition {
    HypotheticalPosition::new(engine, 0, BTreeMap::new())
}

fn actions(position: &HypotheticalPosition) -> Vec<SimulationActionKind> {
    position
        .legal_actions(64)
        .unwrap()
        .actions
        .into_iter()
        .map(|action| action.kind)
        .collect()
}

fn complete_actions(position: &HypotheticalPosition) -> Vec<SimulationActionKind> {
    let actions = position.legal_actions(64).unwrap();
    assert!(actions.complete, "{:?}", actions.actions);
    actions
        .actions
        .into_iter()
        .map(|action| action.kind)
        .collect()
}

fn after(position: &HypotheticalPosition, kind: &SimulationActionKind) -> HypotheticalPosition {
    let action = SimulationAction {
        player: position.actor(),
        kind: kind.clone(),
    };
    match position.fork_after(&action, 100_000).unwrap() {
        SimulationTransition::Complete { position, .. } => position,
        SimulationTransition::WorkLimit { .. } | SimulationTransition::Illegal { .. } => {
            panic!("{kind:?} fits the budget")
        }
    }
}

#[test]
fn x_values_are_search_actions_bounded_by_payable_mana() {
    let root = position(puzzle(
        &[
            on(MOUNTAIN, 1),
            on(MOUNTAIN, 1),
            on(MOUNTAIN, 1),
            on(MOUNTAIN, 1),
            held(FIREBALL, 1),
        ],
        [20, 6],
    ));
    let cast = complete_actions(&root)
        .into_iter()
        .find(|kind| matches!(kind, SimulationActionKind::Cast(_)))
        .unwrap();
    let announced = after(&root, &cast);
    let kinds = complete_actions(&announced);
    let values = kinds
        .iter()
        .filter_map(|kind| match kind {
            SimulationActionKind::ChooseVariables(values) => Some(
                values
                    .iter()
                    .map(|(_, value)| value.get())
                    .collect::<Vec<_>>(),
            ),
            _ => None,
        })
        .collect::<BTreeSet<_>>();
    // {X}{R} from four Mountains: X can be 0 through 3.
    assert_eq!(values, BTreeSet::from([vec![0], vec![1], vec![2], vec![3]]));
    let three =
        SimulationActionKind::ChooseVariables(vec![(crate::state::VariableId(0), GameInt::new(3))]);
    let targeting = after(&announced, &three);
    // Fireball divides its damage among any number of targets, so its target
    // prompt is a multi-target group; every subset of the players is offered.
    let targets = complete_actions(&targeting);
    let opponent = targets
        .iter()
        .find(|kind| {
            matches!(kind, SimulationActionKind::ChooseTargets(groups)
                if groups.iter().flat_map(|group| &group.targets).collect::<Vec<_>>()
                    == [&SimulationTarget::Player(PlayerId(2))])
        })
        .unwrap_or_else(|| panic!("{targets:?}"))
        .clone();
    let paying = after(&targeting, &opponent);
    let payment = actions(&paying);
    assert!(
        payment
            .iter()
            .any(|kind| matches!(kind, SimulationActionKind::PaySource { .. })),
        "{payment:?}"
    );
    if kinds.contains(&SimulationActionKind::CancelChoice) {
        let cancelled = after(&announced, &SimulationActionKind::CancelChoice);
        assert!(cancelled.observe(PlayerId(1)).variable.is_none());
    }
}

#[test]
fn chosen_damage_division_is_a_complete_search_action() {
    let root = position(puzzle(
        &[
            on(MOUNTAIN, 1),
            on(MOUNTAIN, 1),
            on(MOUNTAIN, 1),
            on(MOUNTAIN, 1),
            on(MOUNTAIN, 1),
            held(PYROTECHNICS, 1),
        ],
        [20, 20],
    ));
    let cast = complete_actions(&root)
        .into_iter()
        .find(|kind| matches!(kind, SimulationActionKind::Cast(_)))
        .unwrap();
    let targeting = after(&root, &cast);
    assert_eq!(
        targeting.observe(PlayerId(1)).decision.unwrap().groups[0].division_total,
        Some(4)
    );
    let targets = complete_actions(&targeting);
    assert!(
        targets.iter().any(|kind| matches!(kind,
            SimulationActionKind::ChooseTargets(groups)
                if groups.len() == 1
                    && groups[0].targets == [SimulationTarget::Player(PlayerId(2))]
                    && groups[0].divisions == [4]
        )),
        "{targets:?}"
    );
    assert!(
        targets.iter().any(|kind| matches!(kind,
            SimulationActionKind::ChooseTargets(groups)
                if groups.len() == 1
                    && groups[0].targets.len() == 2
                    && groups[0].divisions == [1, 3]
        )),
        "{targets:?}"
    );
    let answer = targets
        .into_iter()
        .find(|kind| {
            matches!(kind,
                SimulationActionKind::ChooseTargets(groups)
                    if groups[0].targets == [SimulationTarget::Player(PlayerId(2))]
                        && groups[0].divisions == [4]
            )
        })
        .unwrap();
    assert!(
        after(&targeting, &answer)
            .observe(PlayerId(1))
            .payment
            .is_some()
    );
}

#[test]
fn sacrifice_costs_are_paid_before_a_payment_commits() {
    let root = position(puzzle(
        &[on(ATOG, 1), on(ORNITHOPTER, 1), on(SOL_RING, 1)],
        [20, 9],
    ));
    let activate = complete_actions(&root)
        .into_iter()
        .find(|kind| matches!(kind, SimulationActionKind::ActivateAbility { .. }))
        .unwrap();
    let paying = after(&root, &activate);
    let kinds = complete_actions(&paying);
    let sacrifices = kinds
        .iter()
        .filter(|kind| matches!(kind, SimulationActionKind::SacrificeForPayment(_)))
        .count();
    assert_eq!(sacrifices, 2, "{kinds:?}");
    assert!(!kinds.contains(&SimulationActionKind::CommitPayment));
    let sacrifice = kinds
        .iter()
        .find(|kind| matches!(kind, SimulationActionKind::SacrificeForPayment(_)))
        .unwrap()
        .clone();
    let paid = after(&paying, &sacrifice);
    // With the sacrifice paid, production offers AutoPay as well; search
    // omits that convenience and reports the set incomplete.
    let kinds = actions(&paid);
    assert!(
        kinds.contains(&SimulationActionKind::CommitPayment),
        "{kinds:?}"
    );
    let committed = after(&paid, &SimulationActionKind::CommitPayment);
    assert_eq!(committed.observe(PlayerId(1)).stack.len(), 1);
}

#[test]
fn lure_leaves_every_able_blocker_one_declaration() {
    let mut live = puzzle(
        &[
            on(CRAW_WURM, 1),
            Card {
                oracle: LURE,
                owner: 1,
                zone: ZoneKind::Battlefield,
                attached_to: Some(0),
            },
            on(HILL_GIANT, 1),
            on(WALL_OF_WOOD, 2),
            on(HILL_GIANT, 2),
        ],
        [20, 20],
    );
    timing::reach(
        &mut live,
        1,
        PhaseKind::Combat,
        Some(StepKind::DeclareAttackers),
    );
    let attackers = live
        .creatures()
        .into_iter()
        .filter(|object| live.controller(*object) == Some(PlayerId(1)))
        .collect::<Vec<_>>();
    assert_eq!(attackers.len(), 2);
    super::super::simulation_stack_root::submit(
        &mut live,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers,
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    )
    .unwrap();
    timing::reach(
        &mut live,
        1,
        PhaseKind::Combat,
        Some(StepKind::DeclareBlockers),
    );
    let blocking = position(live);
    assert_eq!(blocking.actor(), PlayerId(2));
    let kinds = complete_actions(&blocking);
    // Both able blockers must block the lured Wurm; no other declaration is
    // legal, so search sees exactly one.
    let [SimulationActionKind::Block(blocks)] = kinds.as_slice() else {
        panic!("{kinds:?}");
    };
    assert_eq!(blocks.len(), 2);
    assert_eq!(
        blocks
            .iter()
            .map(|(_, attacker)| *attacker)
            .collect::<BTreeSet<_>>()
            .len(),
        1
    );
    let blocked = after(&blocking, &kinds[0]);
    assert!(blocked.observe(PlayerId(1)).combat.is_some());
}

#[test]
fn a_sacrifice_paid_for_a_mana_ability_is_a_payment_choice() {
    let root = position(puzzle(
        &[on(MOUNTAIN, 1), on(ASHNODS_ALTAR, 1), on(SU_CHI, 1)],
        [20, 6],
    ));
    // The Mountain's mana ability resolves outright; the Altar's is offered
    // as an ability activation whose payment asks which creature to
    // sacrifice.
    let activate = complete_actions(&root)
        .into_iter()
        .find(|kind| matches!(kind, SimulationActionKind::ActivateAbility { .. }))
        .unwrap();
    let paying = after(&root, &activate);
    let kinds = complete_actions(&paying);
    let sacrifices = kinds
        .iter()
        .filter(|kind| matches!(kind, SimulationActionKind::SacrificeForPayment(_)))
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(sacrifices.len(), 1, "{kinds:?}");
    assert!(!kinds.contains(&SimulationActionKind::CommitPayment));
    let paid = after(&paying, &sacrifices[0]);
    assert!(actions(&paid).contains(&SimulationActionKind::CommitPayment));
    let produced = after(&paid, &SimulationActionKind::CommitPayment);
    let view = produced.observe(PlayerId(1));
    assert!(
        view.battlefield.len() < root.observe(PlayerId(1)).battlefield.len(),
        "the sacrificed creature has left the battlefield"
    );
}
