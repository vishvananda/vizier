//! Both recipients preserve the story through a paid cast, entry and removal.
use super::hand_discard_player_view_tests::{
    pass, region, submit, view_roundtrip_and_root, wire_pack,
};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::ZoneKind;
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PuzzleCard, PuzzleSetup, Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000b195","name":"Generic Wire Storykeeper","layout":"normal","mana_cost":"{1}","type_line":"Creature","power":"3","toughness":"3","oracle_text":"Storied\nThis creature gets +1/+0 as long as you have an enduring story."}
{"oracle_id":"00000000-0000-4000-8000-00000000b196","name":"Generic Wire Story Artifact","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{T}: Add {C}."}
{"oracle_id":"00000000-0000-4000-8000-00000000b197","name":"Generic Wire Story Removal","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Destroy target creature."}"#;

fn paired(engine: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(engine, viewer, "storied", stage);
    }
}

pub(crate) fn story_views_roundtrip_initial_payment_acquisition_and_departure() {
    let pack = wire_pack(&format!("{}\n{SOURCE}", super::test_support::CARDS));
    let setup = [
        ("Generic Wire Storykeeper", ZoneKind::Hand),
        ("Generic Wire Story Removal", ZoneKind::Hand),
        ("Generic Wire Story Artifact", ZoneKind::Battlefield),
        ("Generic Wire Story Artifact", ZoneKind::Battlefield),
        ("Generic Wire Story Artifact", ZoneKind::Battlefield),
        ("Forest", ZoneKind::Battlefield),
    ];
    let cards = setup
        .into_iter()
        .map(|(name, zone)| PuzzleCard {
            definition: pack.id_for_name(name).unwrap(),
            owner: A,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([195; 16]),
        [195; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    paired(&engine, "initial");
    let hand = region(&engine, A, ZoneKind::Hand);
    let subject = hand[0];
    let removal = hand[1];
    let result = submit(
        &mut engine,
        &mut id,
        A,
        MagicCommand::CastSpell { object: subject },
    );
    let MagicOutcome::SuspendedPayment(payment) = result else {
        panic!("payment: {result:?}")
    };
    paired(&engine, "payment");
    assert!(matches!(
        submit(
            &mut engine,
            &mut id,
            A,
            MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            }
        ),
        MagicOutcome::Committed(_)
    ));
    paired(&engine, "stack");
    pass(&mut engine, &mut id);
    pass(&mut engine, &mut id);
    paired(&engine, "acquired");
    // A full checkpoint must preserve the player fact after the source resolves.
    let restored = MagicEngine::from_serialization_record(
        engine.card_pack().clone(),
        engine.serialization_record(),
    )
    .unwrap();
    paired(&restored, "checkpoint");
    let definition = engine
        .card_pack()
        .id_for_name("Generic Wire Storykeeper")
        .unwrap();
    let subject = engine
        .state()
        .active_flow_context()
        .unwrap()
        .objects()
        .find(|(_, value)| {
            value
                .representation
                .card_like()
                .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                == Some(definition)
        })
        .unwrap()
        .0;
    let outcome = submit(
        &mut engine,
        &mut id,
        A,
        MagicCommand::CastSpell { object: removal },
    );
    let MagicOutcome::Suspended(targets) = outcome else {
        panic!("targets: {outcome:?}")
    };
    paired(&engine, "removal-target");
    assert!(matches!(
        submit(
            &mut engine,
            &mut id,
            A,
            targets.choose_single(Target::Object(subject)).unwrap()
        ),
        MagicOutcome::Committed(_)
    ));
    pass(&mut engine, &mut id);
    pass(&mut engine, &mut id);
    paired(&engine, "source-departed");
    assert_eq!(region(&engine, A, ZoneKind::Graveyard).len(), 2);
}
