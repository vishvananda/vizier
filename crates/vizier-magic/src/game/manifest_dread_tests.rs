use crate::game::test_support::{Driver, engine_with_card_source_and_opening};
use crate::game::{MagicCommand, MagicOutcome};
use crate::state::ZoneKind;
use vizier_core::{MatchId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-00000000d001";

pub(super) fn manifest_dread_choice_is_private_mandatory_bounded_and_replayable() {
    let source = format!(
        r#"{{"oracle_id":"{SUBJECT}","name":"Generic Dread Spell","layout":"normal","mana_cost":"{{0}}","type_line":"Sorcery","oracle_text":"Manifest dread.","keywords":["Manifest", "Manifest dread"]}}"#
    );
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"dread-runtime-01"),
        &source,
        &[SUBJECT; 12],
        &[SUBJECT; 12],
        2,
    );
    let a = PlayerId(1);
    let b = PlayerId(2);
    let spell = engine.objects_in(engine.location(ZoneKind::Hand, Some(a)))[0];
    let library = engine.location(ZoneKind::Library, Some(a));
    let original = engine.objects_in(library).to_vec();
    let mut driver = Driver::new();
    driver.commit(&mut engine, a, MagicCommand::CastSpell { object: spell });
    driver.checkpoint(&engine);
    assert!(matches!(
        driver.pass_holder(&mut engine),
        MagicOutcome::Committed(_)
    ));
    let MagicOutcome::SuspendedObjectChoice(pending) = driver.pass_holder(&mut engine) else {
        panic!("private library choice");
    };
    assert_eq!(pending.player, a);
    assert_eq!(
        pending.candidates,
        original.iter().rev().take(2).copied().collect::<Vec<_>>()
    );
    assert_eq!(
        engine.visible_region_objects(library.region, a),
        original[original.len() - 2..]
    );
    assert!(engine.visible_region_objects(library.region, b).is_empty());
    assert!(engine.project(a).object_choice.is_some());
    assert!(engine.project(b).object_choice.is_none());
    driver.checkpoint(&engine);
    let choose = |object| MagicCommand::ChooseObject {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        object,
    };
    assert!(matches!(
        driver.submit(&mut engine, a, choose(original[0]), String::new()),
        MagicOutcome::Rejected(_)
    ));
    assert!(matches!(
        driver.submit(&mut engine, b, choose(pending.candidates[0]), String::new()),
        MagicOutcome::Rejected(_)
    ));
    assert!(matches!(
        driver.submit(
            &mut engine,
            a,
            MagicCommand::DecisionCancellation {
                decision_id: pending.id,
                decision_revision: pending.expected_revision
            },
            String::new()
        ),
        MagicOutcome::Rejected(_)
    ));
    driver.commit(&mut engine, a, choose(pending.candidates[1]));
    assert_eq!(engine.objects_in(library).len(), original.len() - 2);
    let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    assert_eq!(battlefield.len(), 1);
    assert_eq!(
        engine
            .current_characteristics(battlefield[0])
            .unwrap()
            .power,
        Some(2_i64.into())
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(a)))
            .len(),
        2
    );
    assert!(engine.stack_objects().is_empty());
}
