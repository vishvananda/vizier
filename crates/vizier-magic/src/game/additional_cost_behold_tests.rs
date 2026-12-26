pub(in crate::game) fn assert_foundation() {
    behold_cost_eligibility_includes_hand_and_controlled_tapped_permanents();
    behold_payment_refusal_is_atomic_and_paid_choices_survive_checkpoint_and_replay();
}
use super::*;
use crate::game::test_support::{Driver, object_in};
use crate::{
    CardPack, MagicCommand, MagicOutcome, ManaPaymentChoice, PaymentSelection, PuzzleCard,
    PuzzleSetup,
};
use vizier_core::MatchId;

const HOST: &str = "00000000-0000-4000-8000-00000000be41";
const DRAGON: &str = "00000000-0000-4000-8000-00000000be42";
const ELF: &str = "00000000-0000-4000-8000-00000000be43";

fn fixture() -> MagicEngine {
    let source = [
        serde_json::json!({"oracle_id":HOST,"name":"Generic Behold Host","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"As an additional cost to cast this spell, behold a Dragon or pay {1}.\nYou gain 1 life.","keywords":["Behold"]}),
        serde_json::json!({"oracle_id":DRAGON,"name":"Generic Behold Dragon","layout":"normal","mana_cost":"{0}","type_line":"Creature — Dragon","power":"1","toughness":"5","oracle_text":""}),
        serde_json::json!({"oracle_id":ELF,"name":"Generic Behold Elf","layout":"normal","mana_cost":"{0}","type_line":"Creature — Elf","power":"1","toughness":"5","oracle_text":""}),
    ].iter().map(ToString::to_string).collect::<Vec<_>>().join("\n");
    let pack = CardPack::from_json_lines(&source).unwrap();
    let cards = [
        (HOST, PlayerId(1), ZoneKind::Hand),
        (DRAGON, PlayerId(1), ZoneKind::Hand),
        (DRAGON, PlayerId(1), ZoneKind::Battlefield),
        (DRAGON, PlayerId(2), ZoneKind::Battlefield),
        (ELF, PlayerId(1), ZoneKind::Battlefield),
        (ELF, PlayerId(1), ZoneKind::Hand),
    ]
    .map(|(oracle, owner, zone)| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: zone == ZoneKind::Battlefield,
        plus_one_counters: 0,
        attached_to: None,
    })
    .to_vec();
    MagicEngine::new_puzzle(
        MatchId([0xbe; 16]),
        [0xbe; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

pub(crate) fn behold_cost_eligibility_includes_hand_and_controlled_tapped_permanents() {
    let mut engine = fixture();
    let player = PlayerId(1);
    let host = object_in(&engine, Some(player), ZoneKind::Hand, HOST);
    let subject = InFlightSubject::Cast(host);
    let subtype = engine
        .pack
        .catalog()
        .registries
        .subtypes
        .id_for("Dragon")
        .unwrap();
    let subtype = vizier_content_magic::BeholdQuality::Subtype(subtype);
    let hand = object_in(&engine, Some(player), ZoneKind::Hand, DRAGON);
    let battlefield = object_in(&engine, None, ZoneKind::Battlefield, DRAGON);
    let choices = candidates(&engine, player, subject, subtype);
    assert!(choices.contains(&hand));
    assert!(
        choices.contains(&battlefield),
        "{choices:?}; {:?}",
        engine.state.objects().get(battlefield)
    );
    assert_eq!(choices.len(), 2);
    assert!(!choices.contains(&host));
    let foreign = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| engine.controller(*object) == Some(PlayerId(2)))
        .unwrap();
    let elf = object_in(&engine, None, ZoneKind::Battlefield, ELF);
    for invalid in [foreign, elf] {
        assert!(!matches(&engine, player, subject, subtype, invalid));
    }
    let ObjectRole::Permanent(permanent) = &mut engine
        .state
        .objects_mut()
        .get_mut(battlefield)
        .unwrap()
        .role
    else {
        panic!("permanent");
    };
    permanent.phased_out = true;
    assert!(!matches(&engine, player, subject, subtype, battlefield));
}

pub(crate) fn behold_payment_refusal_is_atomic_and_paid_choices_survive_checkpoint_and_replay() {
    for zone in [ZoneKind::Hand, ZoneKind::Battlefield] {
        let mut engine = fixture();
        let initial = engine.state.clone();
        let player = PlayerId(1);
        let host = object_in(&engine, Some(player), ZoneKind::Hand, HOST);
        let witness = object_in(
            &engine,
            (zone == ZoneKind::Hand).then_some(player),
            zone,
            DRAGON,
        );
        let elf = object_in(&engine, None, ZoneKind::Battlefield, ELF);
        let mut driver = Driver::new();
        assert!(
            engine
                .semantic_reference_graph(PlayerId(2))
                .unwrap()
                .visible_other_hands
                .is_empty()
        );
        let outcome = driver.submit(
            &mut engine,
            player,
            MagicCommand::CastSpell { object: host },
            String::new(),
        );
        let MagicOutcome::SuspendedPayment(pending) = outcome else {
            panic!("payment: {outcome:?}");
        };
        driver.checkpoint(&engine);
        let before = engine.state.clone();
        let refused = driver.submit(
            &mut engine,
            player,
            MagicCommand::ChoosePayment {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                choice: ManaPaymentChoice::Pay(PaymentSelection {
                    sacrifices: vec![elf],
                    ..Default::default()
                }),
            },
            String::new(),
        );
        assert!(!refused.accepted_boundary(), "{refused:?}");
        assert_eq!(engine.state, before);
        assert!(
            engine
                .semantic_reference_graph(PlayerId(2))
                .unwrap()
                .visible_other_hands
                .is_empty()
        );
        driver.commit(
            &mut engine,
            player,
            MagicCommand::ChoosePayment {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                choice: ManaPaymentChoice::Pay(PaymentSelection {
                    sacrifices: vec![witness],
                    ..Default::default()
                }),
            },
        );
        driver.checkpoint(&engine);
        let graph = engine.semantic_reference_graph(PlayerId(2)).unwrap();
        assert_eq!(
            graph.visible_other_hands.len(),
            usize::from(zone == ZoneKind::Hand)
        );
        assert_eq!(
            engine.state.objects().get(witness).unwrap().location,
            engine.location(zone, (zone == ZoneKind::Hand).then_some(player))
        );
        driver.resolve(&mut engine);
        assert_eq!(engine.player(player).unwrap().life.get(), 21);
        assert_eq!(
            MagicEngine::production_replay(initial, engine.batches()).unwrap(),
            engine.state
        );
    }
}
