//! A search projection carries what search reads and skips presentation.
use std::collections::BTreeMap;

use super::*;
use crate::state::{GameInt, ZoneKind};
use crate::{PuzzleCard, PuzzleSetup, VisibleActionKind};
use vizier_core::MatchId;

const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const FIREBALL: &str = "aa7714b0-2bfb-458a-8ebf-37ec2c53383e";
const HILL_GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";

fn start() -> HypotheticalPosition {
    let pack = crate::game::test_support::supported_playtest_pack();
    let card = |oracle: &str, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner: PlayerId(1),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards = vec![
        card(MOUNTAIN, ZoneKind::Battlefield),
        card(MOUNTAIN, ZoneKind::Battlefield),
        card(HILL_GIANT, ZoneKind::Battlefield),
        card(FIREBALL, ZoneKind::Hand),
    ];
    let engine = MagicEngine::new_puzzle(
        MatchId([67; 16]),
        [68; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    HypotheticalPosition::new(engine, 0, BTreeMap::new())
}

fn after(position: &HypotheticalPosition, kind: SimulationActionKind) -> HypotheticalPosition {
    let action = SimulationAction {
        player: position.actor(),
        kind,
    };
    match position.fork_after(&action, 100_000).unwrap() {
        SimulationTransition::Complete { position, .. } => position,
        SimulationTransition::WorkLimit { .. } | SimulationTransition::Illegal { .. } => {
            panic!("fits the budget")
        }
    }
}

#[test]
fn search_projection_keeps_offers_and_prompts_but_skips_presentation() {
    let root = start();
    let presented = root.engine.project(PlayerId(1));
    let searched = root.engine.project_for_search(PlayerId(1));
    let offers = |view: &crate::MagicView| {
        view.actions
            .iter()
            .map(|offer| (offer.kind, offer.source, offer.ability_ordinal))
            .collect::<Vec<_>>()
    };
    assert_eq!(offers(&presented), offers(&searched));
    assert!(!presented.permanent_details.is_empty());
    assert!(searched.permanent_details.is_empty());
    let cast = |view: &crate::MagicView| {
        view.actions
            .iter()
            .find(|offer| offer.kind == VisibleActionKind::CastSpell)
            .and_then(|offer| offer.preview.clone())
            .unwrap()
    };
    assert!(!cast(&presented).targets.is_empty());
    assert!(cast(&searched).targets.is_empty());
    assert!(cast(&searched).variables.is_empty());

    // The payment prompt keeps its sources and requirements, without a plan.
    let announced = after(&root, SimulationActionKind::Cast(AnalysisHandle(4)));
    let announced = after(
        &announced,
        SimulationActionKind::ChooseVariables(vec![(crate::state::VariableId(0), GameInt::new(1))]),
    );
    let paying = after(
        &announced,
        SimulationActionKind::ChooseTargets(vec![SemanticTargetGroup {
            group_id: 1,
            targets: vec![SimulationTarget::Player(PlayerId(2))],
            divisions: vec![],
        }]),
    );
    let presented = paying.engine.project(PlayerId(1)).payment.unwrap();
    let searched = paying
        .engine
        .project_for_search(PlayerId(1))
        .payment
        .unwrap();
    assert_eq!(presented.sources, searched.sources);
    assert_eq!(presented.remaining, searched.remaining);
    assert!(presented.auto_pay_available);
    assert!(!searched.auto_pay_available);
    assert!(searched.suggested_sources.is_empty());
    // Search actions therefore report the payment prompt complete.
    assert!(paying.legal_actions(64).unwrap().complete);
}
