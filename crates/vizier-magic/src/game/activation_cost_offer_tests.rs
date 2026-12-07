use super::{
    CardPack, MagicCommand, MagicEngine, MagicOutcome, MatchId, PlayerId, ZoneKind, committed,
    meta, object_in,
};
use crate::{AbilityActivation, ManaPaymentChoice, PuzzleCard, PuzzleSetup, VisibleActionKind};

#[path = "activation_mana_cost_choices_tests.rs"]
mod mana_ability_cost_choices;

const PACK: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cardpacks/supported-playtest.vzc"
));
const ATOG: &str = "3095f2cf-05c3-4381-929f-c526b6fc30a7";
const THOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
const SOL_RING: &str = "6ad8011d-3471-4369-9d68-b264cc027487";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

fn board(artifact: Option<(PlayerId, ZoneKind, bool)>) -> MagicEngine {
    let pack = CardPack::from_artifact(PACK).unwrap();
    let card = |oracle, owner, zone, tapped| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        card(ATOG, PlayerId(1), ZoneKind::Battlefield, false),
        card(FOREST, PlayerId(2), ZoneKind::Battlefield, false),
    ];
    if let Some((owner, zone, tapped)) = artifact {
        cards.push(card(THOPTER, owner, zone, tapped));
    }
    MagicEngine::new_puzzle(
        MatchId([91; 16]),
        [17; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn offered(engine: &MagicEngine) -> bool {
    engine
        .project(PlayerId(1))
        .actions
        .iter()
        .any(|offer| offer.kind == VisibleActionKind::ActivateAbility)
}

#[test]
fn sacrifice_activation_is_offered_only_with_a_payable_artifact() {
    super::super::sneak::tests::assert_sneak_regressions();
    super::super::ninjutsu::tests::assert_ninjutsu_regressions();
    super::super::cycling_tests::cycling_discards_its_hand_source_as_a_cost_before_drawing();
    for (artifact, expected) in [
        (None, false),
        (Some((PlayerId(2), ZoneKind::Battlefield, false)), false),
        (Some((PlayerId(1), ZoneKind::Hand, false)), false),
        (Some((PlayerId(1), ZoneKind::Graveyard, false)), false),
        (Some((PlayerId(1), ZoneKind::Battlefield, false)), true),
        (Some((PlayerId(1), ZoneKind::Battlefield, true)), true),
    ] {
        assert_eq!(offered(&board(artifact)), expected, "{artifact:?}");
    }
}

#[test]
fn sacrificing_the_last_artifact_removes_the_activation_offer() {
    let mut engine = board(Some((PlayerId(1), ZoneKind::Battlefield, true)));
    let source = object_in(&engine, None, ZoneKind::Battlefield, ATOG);
    let artifact = object_in(&engine, None, ZoneKind::Battlefield, THOPTER);
    assert!(offered(&engine));
    let outcome = engine.submit(
        meta(&engine, PlayerId(1), 1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
    let MagicOutcome::SuspendedPayment(choice) = outcome else {
        panic!("sacrifice choice: {outcome:?}")
    };
    for mut projection in [
        crate::ViewerProjection::new(PlayerId(1), 1),
        crate::ViewerProjection::for_player_view(PlayerId(1), 1),
        crate::ViewerProjection::for_search(PlayerId(1), 1),
    ] {
        let payment = engine.project_with(&mut projection).payment.unwrap();
        assert_eq!(payment.sacrifices.len(), 1);
        assert_eq!(payment.sacrifices[0].label, "Sacrifice");
    }
    committed(&engine.submit(
        meta(&engine, PlayerId(1), 1),
        MagicCommand::ChoosePayment {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![artifact],
            },
        },
    ));
    assert!(!offered(&engine));
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .len(),
        1
    );
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
    mana_ability_cost_choices::verify_sacrifice_mana_ability_requires_creatures_and_can_choose_each_activation();
    crate::game::activation::source_cost_reference_tests::verify_self_sacrifice_uses_its_snapshot_after_earlier_cost_moves();
}

#[test]
fn sacrificing_a_source_whose_mana_is_in_the_pool_still_commits() {
    crate::game::forecast::tests::reveal_survives_resolution_and_checkpoint_then_expires_with_upkeep();
    crate::game::forecast::tests::leaving_hand_forgets_the_revealed_incarnation();
    crate::game::forecast::tests::other_designations_on_a_concealed_source_still_refuse();
    let pack = CardPack::from_artifact(PACK).unwrap();
    let card = |oracle| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner: PlayerId(1),
        zone: ZoneKind::Battlefield,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards = vec![card(ATOG), card(SOL_RING)];
    let mut engine = MagicEngine::new_puzzle(
        MatchId([92; 16]),
        [18; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let ring = object_in(&engine, None, ZoneKind::Battlefield, SOL_RING);
    let atog = object_in(&engine, None, ZoneKind::Battlefield, ATOG);
    committed(&engine.submit(
        meta(&engine, PlayerId(1), 1),
        MagicCommand::ActivateManaAbility {
            activation: crate::ManaAbilityActivation {
                source: ring,
                ability_ordinal: 0,
                mana_kind: None,
                sacrifice: None,
                counters_removed: None,
            },
        },
    ));
    let MagicOutcome::SuspendedPayment(choice) = engine.submit(
        meta(&engine, PlayerId(1), 2),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: atog,
                ability_ordinal: 0,
            },
        },
    ) else {
        panic!("sacrifice choice")
    };
    // The Sol Ring's two colorless mana stay in the pool while it leaves.
    committed(&engine.submit(
        meta(&engine, PlayerId(1), 2),
        MagicCommand::ChoosePayment {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            choice: ManaPaymentChoice::Pay(crate::PaymentSelection {
                sacrifices: vec![ring],
                ..crate::PaymentSelection::default()
            }),
        },
    ));
    let view = engine.project(PlayerId(1));
    assert_eq!(view.stack.len(), 1);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .len(),
        1
    );
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
}
