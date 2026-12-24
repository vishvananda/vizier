//! A node craft activation links the paid materials and returns its source.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::{ObjectRole, ZoneKind};
use crate::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PuzzleCard,
    PuzzleSetup,
};
use vizier_core::{MatchId, PlayerId};
const A: PlayerId = PlayerId(1);
const HOST: &str = "00000000-0000-4000-8000-000000c16701";
const MATERIAL: &str = "00000000-0000-4000-8000-000000c16702";

#[test]
fn node_craft_exiles_paid_objects_and_returns_the_source_transformed() {
    let fixture = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/foundation-craft.jsonl"
    ));
    let sources = fixture
        .lines()
        .filter(|line| line.contains(HOST) || line.contains(MATERIAL))
        .collect::<Vec<_>>()
        .join("\n");
    let pack = node_fixture_pack(&sources);
    let card = |id, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner: A,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards = vec![
        card(HOST, ZoneKind::Battlefield),
        card(MATERIAL, ZoneKind::Graveyard),
    ];
    let mut engine = MagicEngine::new_puzzle(
        MatchId([117; 16]),
        [117; 32],
        pack,
        &PuzzleSetup {
            life: [20; 2],
            cards,
        },
    )
    .unwrap();
    let source = object_in(&engine, None, ZoneKind::Battlefield, HOST);
    let material = object_in(&engine, Some(A), ZoneKind::Graveyard, MATERIAL);
    let mut driver = Driver::new();
    let MagicOutcome::SuspendedPayment(payment) = driver.submit(
        &mut engine,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
        String::new(),
    ) else {
        panic!("craft material selection")
    };
    driver.commit(
        &mut engine,
        A,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![material],
            },
        },
    );
    let stack = engine.objects_in(engine.location(ZoneKind::Stack, None))[0];
    let ObjectRole::StackAbility(ability) = &engine.state.objects().get(stack).unwrap().role else {
        panic!("stack ability")
    };
    assert_ne!(ability.source, ability.choices.ordered_objects[0]);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    let returned = object_in(&engine, None, ZoneKind::Battlefield, HOST);
    assert_ne!(returned, source);
    let card = engine
        .pack
        .catalog()
        .card(engine.pack.id_for_oracle(HOST).unwrap())
        .unwrap();
    assert_eq!(
        engine.current_characteristics(returned).unwrap().name,
        engine.pack.catalog().face(card.faces[1]).unwrap().name
    );
    assert_eq!(
        engine
            .state
            .objects()
            .get(returned)
            .unwrap()
            .designations
            .iter()
            .filter(|entry| entry.kind == crate::state::craft::MATERIAL_DESIGNATION)
            .count(),
        1
    );
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}
