//! Life-payment roots preserve public selection, hidden information, and settlement.
use vizier_core::PlayerId;
use vizier_magic::{
    MagicCommand, MagicEngine, ManaPaymentChoice, ObjectGroupChoiceKind, PaymentSelection,
};

use crate::player_view_sequence_tests::{checkpoint, pass, ready, rebuild, submit};

const CLEANSING: &str = include_str!("../../../compliance/cases/sets/DRK/cleansing.mtg");

#[test]
fn life_protected_destruction_agrees_through_player_view() {
    crate::player_view_retained_cost_tests::compare_cases(&[("sets/DRK/cleansing", 0)]);
}

fn prefixes(source: &str) -> Vec<MagicEngine> {
    let mut fixture = ready(source);
    submit(
        &mut fixture.engine,
        fixture.players["A"],
        MagicCommand::CastSpell {
            object: fixture.objects["cleansing"],
        },
    );
    let pending = fixture.engine.pending_payment().unwrap();
    // The fixture has exactly three white pool units. This continuation test
    // never enumerates competing mana orders.
    submit(
        &mut fixture.engine,
        pending.player,
        MagicCommand::ChoosePayment {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                floating: vec![0, 0, 0],
                ..Default::default()
            }),
        },
    );
    for _ in 0..8 {
        if fixture.engine.pending_object_group_decision().is_some() {
            break;
        }
        pass(&mut fixture.engine);
    }
    let mut positions = Vec::new();
    while fixture.engine.pending_object_group_decision().is_some() {
        assert!(positions.len() < fixture.players.len());
        positions.push(checkpoint(&fixture.engine));
        choose(&mut fixture.engine, 0);
    }
    assert_eq!(positions.len(), fixture.players.len());
    positions
}

fn choose(engine: &mut MagicEngine, mask: usize) {
    let decision = engine.pending_object_group_decision().unwrap();
    assert_eq!(
        decision.kind,
        ObjectGroupChoiceKind::CoordinatedLandSelection
    );
    let objects = decision
        .candidates
        .iter()
        .enumerate()
        .filter_map(|(index, &object)| (mask & (1 << index) != 0).then_some(object))
        .collect();
    submit(engine, decision.player, decision.choose(objects).unwrap());
}

#[test]
fn life_payment_rebuilds_every_offer_before_joint_destruction() {
    for source in [
        CLEANSING.to_owned(),
        CLEANSING.replace("player A { life = 20; }", "player A { life = 1; }"),
        CLEANSING.replace(
            "player B { life = 20; }",
            "player B { life = 20; }\n  player C { life = 20; }",
        ),
    ] {
        for engine in prefixes(&source) {
            let pending = engine.pending_object_group_decision().unwrap();
            assert_eq!(pending.candidates.len(), 2);
            let graph = engine.semantic_reference_graph(pending.player).unwrap();
            let root = rebuild(&engine, &graph).expect("life-payment root");
            for mask in 0_usize..(1 << pending.candidates.len()) {
                if pending.maximum < mask.count_ones() {
                    continue;
                }
                let mut native = checkpoint(&engine);
                let mut rebuilt = checkpoint(&root);
                choose(&mut native, mask);
                choose(&mut rebuilt, mask);
                for viewer in engine.players() {
                    assert_eq!(
                        rebuilt.semantic_reference_graph(viewer).unwrap(),
                        native.semantic_reference_graph(viewer).unwrap(),
                        "payment mask {mask}, viewer {viewer:?}"
                    );
                }
            }

            let mut forged = graph.clone();
            forged.pending_object_group.as_mut().unwrap().maximum += 1;
            assert!(rebuild(&engine, &forged).is_err());
        }
    }
}

#[test]
fn life_payment_graph_hides_unrelated_library_twins() {
    let twins = ["Forest", "Swamp"].map(|name| {
        let source = CLEANSING.replace("mana A =", &format!("card \"{name}\" as $hidden {{ owner = B; controller = B; zone = library; }}\n  mana A ="));
        prefixes(&source)
    });
    assert_eq!(twins[0].len(), 2);
    for (left, right) in twins[0].iter().zip(&twins[1]) {
        for viewer in [PlayerId(1), PlayerId(2)] {
            assert_eq!(
                left.semantic_reference_graph(viewer).unwrap(),
                right.semantic_reference_graph(viewer).unwrap()
            );
        }
    }
}
