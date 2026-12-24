use super::{
    CardPack, MagicCommand, MagicEngine, MatchId, PlayerId, ZoneKind, committed, meta, object_in,
};
use crate::state::ManaKind;
use crate::{MagicOutcome, ManaAbilityActivation, ManaPaymentChoice, PuzzleCard, PuzzleSetup};

const MANA_SOURCE: &str = "00000000-0000-0000-0000-000000000001";
const FODDER: &str = "00000000-0000-0000-0000-000000000002";
const MORE_FODDER: &str = "00000000-0000-0000-0000-000000000003";
const NONCREATURE: &str = "00000000-0000-0000-0000-000000000004";
const CARDS: &str = r#"
{"oracle_id":"00000000-0000-0000-0000-000000000001","name":"Generic Creature Sacrifice Mana Source","layout":"normal","mana_cost":"{3}","type_line":"Artifact","oracle_text":"Sacrifice a creature: Add one mana of any color.","keywords":[],"produced_mana":null}
{"oracle_id":"00000000-0000-0000-0000-000000000002","name":"Generic Fodder Creature","layout":"normal","mana_cost":"{0}","type_line":"Creature — Thopter","oracle_text":"","power":"1","toughness":"1","keywords":[],"produced_mana":null}
{"oracle_id":"00000000-0000-0000-0000-000000000003","name":"Another Fodder Creature","layout":"normal","mana_cost":"{0}","type_line":"Creature — Thopter","oracle_text":"","power":"1","toughness":"1","keywords":[],"produced_mana":null}
{"oracle_id":"00000000-0000-0000-0000-000000000004","name":"Generic Noncreature Artifact","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{T}: Add {C}.","keywords":[],"produced_mana":["C"]}
"#;

pub(super) fn verify_sacrifice_mana_ability_requires_creatures_and_can_choose_each_activation() {
    let pack = CardPack::from_json_lines(CARDS).expect("card pack");
    let card = |oracle| PuzzleCard {
        definition: pack.id_for_oracle(oracle).expect("card definition"),
        owner: PlayerId(1),
        zone: ZoneKind::Battlefield,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards = vec![
        card(MANA_SOURCE),
        card(FODDER),
        card(MORE_FODDER),
        card(NONCREATURE),
    ];
    let mut engine = MagicEngine::new_puzzle(
        MatchId([93; 16]),
        [19; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("puzzle");
    let altar = object_in(&engine, None, ZoneKind::Battlefield, MANA_SOURCE);
    let fodder = object_in(&engine, None, ZoneKind::Battlefield, FODDER);
    let more_fodder = object_in(&engine, None, ZoneKind::Battlefield, MORE_FODDER);
    let noncreature = object_in(&engine, None, ZoneKind::Battlefield, NONCREATURE);

    let selected = ManaAbilityActivation {
        source: altar,
        ability_ordinal: 0,
        mana_kind: Some(ManaKind::Green.into()),
        sacrifice: None,
        counters_removed: None,
    };
    let outcome = engine.submit(
        meta(&engine, PlayerId(1), 1),
        MagicCommand::ActivateManaAbility {
            activation: selected,
        },
    );
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("mana ability payment choice: {outcome:?}")
    };
    assert!(payment.sacrifices.contains(&fodder));
    assert!(payment.sacrifices.contains(&more_fodder));
    assert!(!payment.sacrifices.contains(&noncreature));
    assert!(!payment.sacrifices.contains(&altar));
    assert!(matches!(
        engine.submit(
            meta(&engine, PlayerId(1), 1),
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::AutoPay {
                    sacrifices: vec![noncreature],
                },
            },
        ),
        MagicOutcome::Rejected(_)
    ));
    committed(&engine.submit(
        meta(&engine, PlayerId(1), 1),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![fodder],
            },
        },
    ));
    assert_eq!(engine.player(PlayerId(1)).unwrap().mana.len(), 1);
    assert_eq!(
        engine.player(PlayerId(1)).unwrap().mana[0].kind,
        ManaKind::Green
    );
    assert!(engine.project(PlayerId(1)).stack.is_empty());

    let fodder_definition = engine
        .pack
        .id_for_oracle(FODDER)
        .expect("fodder definition");
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .iter()
            .any(|object| engine.card_definition(*object) == Some(fodder_definition))
    );
    let selected = ManaAbilityActivation {
        source: altar,
        ability_ordinal: 0,
        mana_kind: Some(ManaKind::Blue.into()),
        sacrifice: None,
        counters_removed: None,
    };
    let MagicOutcome::SuspendedPayment(payment) = engine.submit(
        meta(&engine, PlayerId(1), 2),
        MagicCommand::ActivateManaAbility {
            activation: selected,
        },
    ) else {
        panic!("second activation payment choice")
    };
    committed(&engine.submit(
        meta(&engine, PlayerId(1), 2),
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::AutoPay {
                sacrifices: vec![more_fodder],
            },
        },
    ));
    assert_eq!(
        engine
            .player(PlayerId(1))
            .unwrap()
            .mana
            .iter()
            .map(|unit| unit.kind)
            .collect::<Vec<_>>(),
        [ManaKind::Green, ManaKind::Blue]
    );
    assert!(engine.project(PlayerId(1)).stack.is_empty());
    assert!(matches!(
        engine.submit(
            meta(&engine, PlayerId(1), 3),
            MagicCommand::ActivateManaAbility {
                activation: selected
            },
        ),
        MagicOutcome::Rejected(_)
    ));
    assert_eq!(
        MagicEngine::production_replay(engine.initial_state().clone(), engine.batches()).unwrap(),
        engine.state
    );
}
