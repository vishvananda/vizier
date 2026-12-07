use crate::game::test_support::{Driver, object_in};
use crate::state::ZoneKind;
use crate::{
    AbilityActivation, CardPack, MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice,
    PuzzleCard, PuzzleSetup,
};
use vizier_core::{MatchId, PlayerId};

const SOURCE: &str = "00000000-0000-4000-8000-000000005981";
const TWO: &str = "00000000-0000-4000-8000-000000005982";
const THREE: &str = "00000000-0000-4000-8000-000000005983";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000005981","name":"Generic Evidence Activator","layout":"normal","type_line":"Artifact","oracle_text":"Collect evidence 4: You gain 2 life.","keywords":["Collect evidence"]}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000005982","name":"Generic Two Evidence","layout":"normal","mana_cost":"{2}","type_line":"Artifact Creature","power":"1","toughness":"1","oracle_text":""}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000005983","name":"Generic Three Evidence","layout":"normal","mana_cost":"{3}","type_line":"Artifact Creature","power":"1","toughness":"1","oracle_text":""}"#,
);

pub(crate) fn activation_validates_and_exiles_evidence_before_resolution_and_replays_payment() {
    let mut engine = board("You gain 2 life.");
    let a = PlayerId(1);
    let source = object_in(&engine, None, ZoneKind::Battlefield, SOURCE);
    let two = object_in(&engine, Some(a), ZoneKind::Graveyard, TWO);
    let three = object_in(&engine, Some(a), ZoneKind::Graveyard, THREE);
    let foreign = object_in(&engine, Some(PlayerId(2)), ZoneKind::Graveyard, THREE);
    let mut driver = Driver::new();
    let outcome = driver.submit(
        &mut engine,
        a,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("{outcome:?}");
    };
    assert!(payment.sacrifices.contains(&two));
    assert!(payment.sacrifices.contains(&three));
    assert!(!payment.sacrifices.contains(&foreign));
    driver.checkpoint(&engine);
    for sacrifices in [vec![two], vec![two, two], vec![two, foreign]] {
        let outcome = driver.submit(
            &mut engine,
            a,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::AutoPay { sacrifices },
            },
            String::new(),
        );
        assert_eq!(
            outcome,
            MagicOutcome::Rejected(crate::CommandRejection::CannotPay)
        );
        assert!(
            engine
                .objects_in(engine.location(ZoneKind::Graveyard, Some(a)))
                .contains(&two)
        );
    }
    driver.commit(
        &mut engine,
        a,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![two, three],
            },
        },
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .len(),
        2
    );
    assert_eq!(engine.player(a).unwrap().life.get(), 20);
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    assert_eq!(engine.player(a).unwrap().life.get(), 22);
}

fn board(reward: &str) -> MagicEngine {
    let reward = reward
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n");
    let pack = CardPack::from_json_lines(&CARDS.replace("You gain 2 life.", &reward).replace(
        "\"type_line\":\"Artifact\",\"oracle_text\"",
        "\"type_line\":\"Creature\",\"power\":\"2\",\"toughness\":\"3\",\"oracle_text\"",
    ))
    .unwrap();
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: [
            (SOURCE, 1, ZoneKind::Battlefield),
            (TWO, 1, ZoneKind::Battlefield),
            (TWO, 1, ZoneKind::Graveyard),
            (THREE, 1, ZoneKind::Graveyard),
            (THREE, 2, ZoneKind::Graveyard),
        ]
        .map(|(oracle, player, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner: PlayerId(player),
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .into(),
    };
    MagicEngine::new_puzzle(MatchId([98; 16]), [98; 32], pack, &setup).unwrap()
}

pub(crate) fn characteristic_reward_modifies_the_activator_instead_of_its_exiled_evidence() {
    let mut engine = board(
        "This creature becomes a Human Detective with base power and toughness 4/4 and gains vigilance.",
    );
    let a = PlayerId(1);
    let source = object_in(&engine, None, ZoneKind::Battlefield, SOURCE);
    let two = object_in(&engine, Some(a), ZoneKind::Graveyard, TWO);
    let three = object_in(&engine, Some(a), ZoneKind::Graveyard, THREE);
    let mut driver = Driver::new();
    let outcome = driver.submit(
        &mut engine,
        a,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("{outcome:?}");
    };
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        a,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![two, three],
            },
        },
    );
    driver.resolve(&mut engine);
    driver.checkpoint(&engine);
    let current = engine.current_characteristics(source).unwrap();
    assert_eq!(current.power.unwrap().get(), 4);
    assert_eq!(current.toughness.unwrap().get(), 4);
    for subtype in ["Human", "Detective"] {
        assert!(
            current.type_line.subtypes.contains(
                &engine
                    .pack
                    .catalog()
                    .registries
                    .subtypes
                    .id_for(subtype)
                    .unwrap()
            )
        );
    }
    assert!(
        current.keywords.contains(
            &engine
                .pack
                .catalog()
                .registries
                .keywords
                .id_for("Vigilance")
                .unwrap()
        )
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .len(),
        2
    );
}

pub(crate) fn granted_static_ability_updates_other_objects_after_their_memo_was_warmed() {
    let mut engine = board(
        "This creature becomes a Human Detective with base power and toughness 4/4 and gains vigilance.\n{0}: If this creature is a Detective, it becomes a legendary creature named Generic Stalwart, it has base power and toughness 5/5, and it gains \"Other creatures you control have indestructible.\"",
    );
    let a = PlayerId(1);
    let source = object_in(&engine, None, ZoneKind::Battlefield, SOURCE);
    let ally = object_in(&engine, None, ZoneKind::Battlefield, TWO);
    let two = object_in(&engine, Some(a), ZoneKind::Graveyard, TWO);
    let three = object_in(&engine, Some(a), ZoneKind::Graveyard, THREE);
    let mut driver = Driver::new();
    let outcome = driver.submit(
        &mut engine,
        a,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
        String::new(),
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("{outcome:?}");
    };
    driver.commit(
        &mut engine,
        a,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![two, three],
            },
        },
    );
    driver.resolve(&mut engine);
    let indestructible = engine
        .pack
        .catalog()
        .registries
        .keywords
        .id_for("Indestructible")
        .unwrap();
    assert!(
        !engine
            .current_characteristics(ally)
            .unwrap()
            .keywords
            .contains(&indestructible)
    );
    driver.commit(
        &mut engine,
        a,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 1,
            },
        },
    );
    driver.resolve(&mut engine);
    driver.checkpoint(&engine);
    assert!(
        engine
            .current_characteristics(ally)
            .unwrap()
            .keywords
            .contains(&indestructible)
    );
    assert!(
        !engine
            .current_characteristics(source)
            .unwrap()
            .keywords
            .contains(&indestructible)
    );
    assert_eq!(
        engine
            .current_characteristics(source)
            .unwrap()
            .power
            .unwrap()
            .get(),
        5
    );
}
