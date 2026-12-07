//! Null-world policy cannot borrow native forced-pass answers or memo keys.

use crate::game::analysis::simulation_actions::Context;
use crate::game::test_support::Driver;
use crate::state::ZoneKind;
use crate::{
    CardPack, HypotheticalPosition, MagicCommand, MagicEngine, PuzzleCard, PuzzleSetup,
    SimulationActionKind, SimulationTransition, VisibleActionKind,
};
use std::collections::BTreeMap;
use std::sync::OnceLock;
use vizier_core::{MatchId, PlayerId};

const PLAYER: PlayerId = PlayerId(1);

fn position(with_land: bool) -> HypotheticalPosition {
    static PACK: OnceLock<CardPack> = OnceLock::new();
    let pack = PACK
        .get_or_init(|| {
            let source = std::fs::read_to_string(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/cards/player-view-null-world.jsonl"
            ))
            .unwrap();
            CardPack::from_json_lines(&source).unwrap()
        })
        .clone();
    let mut rows = vec![
        ("Forest", PLAYER, ZoneKind::Battlefield),
        ("Forest", PLAYER, ZoneKind::Battlefield),
        ("Grizzly Bears", PLAYER, ZoneKind::Hand),
    ];
    if with_land {
        rows.push(("Forest", PLAYER, ZoneKind::Hand));
        rows.push(("Generic Grove // Generic Sleeper", PLAYER, ZoneKind::Hand));
        rows.push((
            "Generic Verdant Gate // Generic Sunlit Gate",
            PLAYER,
            ZoneKind::Hand,
        ));
    }
    for player in [PLAYER, PlayerId(2)] {
        rows.extend(std::iter::repeat_n(
            ("Forest", player, ZoneKind::Library),
            6,
        ));
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([245; 16]),
        [246; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards: rows
                .into_iter()
                .map(|(name, owner, zone)| PuzzleCard {
                    definition: pack.id_for_name(name).unwrap(),
                    owner,
                    zone,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                })
                .collect(),
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    for activation in engine.available_mana_abilities(PLAYER) {
        driver.commit(
            &mut engine,
            PLAYER,
            MagicCommand::ActivateManaAbility { activation },
        );
    }
    HypotheticalPosition::new(engine, 245, BTreeMap::new())
}

#[test]
fn inert_hand_uses_filtered_actions_to_determine_forced_passes() {
    let native = position(false);
    let native_actions = native.legal_actions(32).unwrap();
    assert!(native_actions.complete);
    assert!(
        native_actions
            .actions
            .iter()
            .any(|action| matches!(action.kind, SimulationActionKind::Cast(_)))
    );
    assert_eq!(native.pass_offers(), Some(false));
    let key = native.transposition_key();
    let proof = native.proof_key();
    let inert = native.clone().with_inert_hand(PLAYER);
    assert_eq!(inert.pass_offers(), None);
    let actions = inert.legal_actions(32).unwrap();
    assert!(actions.complete);
    assert_eq!(actions.actions.len(), 1);
    assert!(matches!(
        actions.actions[0].kind,
        SimulationActionKind::Pass
    ));
    assert_ne!(inert.transposition_key(), key);
    assert_ne!(inert.proof_key(), proof);
    assert!(
        inert
            .engine
            .project(PLAYER)
            .actions
            .iter()
            .any(|offer| offer.kind == VisibleActionKind::CastSpell)
    );
    let SimulationTransition::Complete {
        position: after, ..
    } = inert.fork_after(&actions.actions[0], 100_000).unwrap()
    else {
        panic!("filtered pass must execute");
    };
    assert_eq!(after.inert_hand, Some(PLAYER));
    assert_eq!(after.actor(), PlayerId(2));
}

#[test]
fn inert_hand_preserves_land_play_and_native_casts_across_forks() {
    let native = position(true);
    let inert = native.clone().with_inert_hand(PLAYER);
    let actions = inert.legal_actions(32).unwrap();
    assert!(actions.complete);
    assert!(
        !actions
            .actions
            .iter()
            .any(|action| matches!(action.kind, SimulationActionKind::Cast(_)))
    );
    let context = Context::new(&native, PLAYER).unwrap();
    let back_is_land = |action: &crate::SimulationAction| {
        let SimulationActionKind::PlayBackFace(handle) = action.kind else {
            return None;
        };
        let object = context.object(handle).unwrap();
        let definition = native.engine.card_definition(object).unwrap();
        let face = native.engine.pack.modal_back_face(definition).unwrap();
        Some(native.engine.pack.is_land_face(face))
    };
    assert_eq!(
        actions
            .actions
            .iter()
            .filter_map(back_is_land)
            .collect::<Vec<_>>(),
        vec![true]
    );
    let native_backs = native
        .legal_actions(32)
        .unwrap()
        .actions
        .iter()
        .filter_map(back_is_land)
        .collect::<Vec<_>>();
    assert_eq!(native_backs.len(), 2);
    assert!(native_backs.contains(&false));
    assert!(native_backs.contains(&true));
    let land = actions
        .actions
        .iter()
        .find(|action| matches!(action.kind, SimulationActionKind::PlayLand(_)))
        .unwrap();
    let SimulationTransition::Complete {
        position: after, ..
    } = inert.fork_after(land, 100_000).unwrap()
    else {
        panic!("null world may play its land");
    };
    assert_eq!(after.inert_hand, Some(PLAYER));
    let next = after.legal_actions(32).unwrap();
    assert!(
        !next
            .actions
            .iter()
            .any(|action| matches!(action.kind, SimulationActionKind::Cast(_)))
    );
    assert!(
        next.actions
            .iter()
            .any(|action| matches!(action.kind, SimulationActionKind::ActivateMana { .. }))
    );
    assert!(
        native
            .legal_actions(32)
            .unwrap()
            .actions
            .iter()
            .any(|action| matches!(action.kind, SimulationActionKind::Cast(_)))
    );
}
