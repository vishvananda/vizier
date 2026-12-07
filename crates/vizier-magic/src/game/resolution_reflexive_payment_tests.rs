use super::*;
use crate::game::test_support::Driver;
use crate::{CardPack, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

pub(crate) fn only_a_paid_reflexive_cost_queues_its_separate_companion() {
    let source = serde_json::json!({
        "oracle_id":"00000000-0000-4000-8000-000000009881", "name":"Generic Reflexive Source",
        "layout":"normal", "type_line":"Creature", "power":"2", "toughness":"2",
        "oracle_text":"At the beginning of combat on your turn, you may pay {1}. When you do, create a Sorcerer Role token attached to target creature you control."
    }).to_string();
    let pack = CardPack::from_json_lines(&source).unwrap();
    let setup = PuzzleSetup {
        life: [20, 20],
        cards: vec![PuzzleCard {
            definition: pack.catalog().cards[0].id,
            owner: PlayerId(1),
            zone: crate::state::ZoneKind::Battlefield,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        }],
    };
    let engine = &mut MagicEngine::new_puzzle(MatchId([87; 16]), [87; 32], pack, &setup).unwrap();
    let mut driver = Driver::new();
    let stack = engine.location(crate::state::ZoneKind::Stack, None);
    for _ in 0..8 {
        if !engine.objects_in(stack).is_empty() {
            break;
        }
        driver.pass_holder(engine);
    }
    let object = *engine.objects_in(stack).last().expect("combat trigger");
    let ability = engine
        .rules_query()
        .resolution_ability(object)
        .unwrap()
        .into_owned();
    let definition = engine.pack.catalog().ability(ability.definition).unwrap();
    assert!(definition.targets.is_empty());
    let before = engine.serialization_record();
    assert!(
        consequence(
            engine,
            &ability,
            definition,
            ResolutionPaymentOutcome::Declined
        )
        .unwrap()
        .is_none()
    );
    let Some(MagicEventKind::PendingTriggersChanged {
        before: pending_before,
        after,
        ..
    }) = consequence(engine, &ability, definition, ResolutionPaymentOutcome::Paid).unwrap()
    else {
        panic!("paid reflexive trigger");
    };
    assert!(pending_before.is_empty());
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].controller, ability.controller);
    let crate::state::PendingTriggerOrigin::Card {
        ability: child,
        source,
        ..
    } = &after[0].origin
    else {
        panic!("card companion");
    };
    assert_ne!(*child, definition.id);
    assert_eq!(*source, ability.source);
    assert_eq!(
        engine.pack.catalog().ability(*child).unwrap().targets.len(),
        1
    );
    let companion = engine.pack.catalog().ability(*child).unwrap();
    assert!(crate::game::trigger_capture_schema::valid(
        companion,
        engine.pack.catalog(),
        &[]
    ));
    assert!(!crate::game::trigger_capture_schema::valid(
        companion,
        engine.pack.catalog(),
        &[crate::state::TypedValue::Player(PlayerId(1))]
    ));
    assert_eq!(engine.serialization_record(), before, "planning is pure");
    let mut ordinary = definition.clone();
    let ResolutionPaymentCost::FixedReflexive { cost, .. } =
        ordinary.resolution_payment.as_ref().unwrap().cost
    else {
        panic!("fixed mana reflexive cost");
    };
    ordinary.resolution_payment.as_mut().unwrap().cost = ResolutionPaymentCost::Fixed(cost);
    assert!(
        consequence(engine, &ability, &ordinary, ResolutionPaymentOutcome::Paid)
            .unwrap()
            .is_none()
    );
}
