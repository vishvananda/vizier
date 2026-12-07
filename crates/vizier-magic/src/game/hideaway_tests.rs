use crate::game::test_support::{Driver, engine_with_card_source_and_opening};
use crate::game::{MagicCommand, MagicOutcome};
use crate::state::ZoneKind;
use vizier_core::{MatchId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-00000000de01";

pub(super) fn hideaway_choice_is_private_mandatory_and_replayable() {
    let source = serde_json::json!({
        "oracle_id":SUBJECT,"name":"Generic Runtime Cache","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"2","toughness":"1",
        "oracle_text":"Hideaway 4\nThis creature enters tapped.\nWhen this creature leaves the battlefield, put the exiled card into its owner's hand.","keywords":["Hideaway"]
    }).to_string();
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"hideaway-test-01"),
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
    let mut pending = None;
    for _ in 0..8 {
        let outcome = driver.pass_holder(&mut engine);
        match outcome {
            MagicOutcome::SuspendedObjectChoice(choice) => {
                pending = Some(choice);
                break;
            }
            MagicOutcome::Committed(_) => {}
            other => panic!("resolving hideaway: {other:?}"),
        }
    }
    let pending = pending.expect("entry choice");
    assert_eq!(pending.player, a);
    assert_eq!(
        pending.candidates,
        original.iter().rev().take(4).copied().collect::<Vec<_>>()
    );
    assert_eq!(
        engine.visible_region_objects(library.region, a),
        original[original.len() - 4..]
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
    driver.commit(&mut engine, a, choose(pending.candidates[2]));
    driver.checkpoint(&engine);
    assert_eq!(
        engine.objects_in(library).last(),
        original.get(original.len() - 5)
    );
    let exile = engine.objects_in(engine.location(ZoneKind::Exile, None));
    assert_eq!(exile.len(), 1);
    assert_eq!(engine.objects_in(library).len(), original.len() - 1);
    assert!(engine.stack_objects().is_empty());
    let card = exile[0];
    assert!(
        engine
            .rules_query()
            .object_knowledge(a, card)
            .contains(crate::state::KnowledgeMask::DEFINITION)
    );
    assert!(
        !engine
            .rules_query()
            .object_knowledge(b, card)
            .contains(crate::state::KnowledgeMask::DEFINITION)
    );
    let permanent = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    let crate::state::ObjectRole::Permanent(state) =
        &engine.state.objects().get(permanent).unwrap().role
    else {
        panic!("cache permanent");
    };
    assert!(state.tapped);
    change_controller(&mut engine, permanent, b);
    assert!(
        engine
            .rules_query()
            .object_knowledge(b, card)
            .contains(crate::state::KnowledgeMask::DEFINITION)
    );
    change_controller(&mut engine, permanent, a);
    assert!(
        engine
            .rules_query()
            .object_knowledge(b, card)
            .contains(crate::state::KnowledgeMask::DEFINITION)
    );
    assert!(
        engine
            .rules_query()
            .object_knowledge(a, card)
            .contains(crate::state::KnowledgeMask::DEFINITION)
    );
    Driver::new().checkpoint(&engine);
}

fn change_controller(
    engine: &mut crate::MagicEngine,
    object: vizier_core::ObjectId,
    controller: PlayerId,
) {
    use crate::state::{MagicEventKind, ObjectRole, RulesSource};
    let ObjectRole::Permanent(before) = &engine.state.objects().get(object).unwrap().role else {
        panic!("permanent");
    };
    let mut after = before.clone();
    after.base_controller = controller;
    let event = MagicEventKind::PermanentChanged {
        object,
        before: before.clone(),
        after,
        tapped_by: None,
    };
    let meta = crate::MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: vizier_core::ClientCommandId(500 + engine.state.revision.0),
        actor: vizier_core::ActorId(1),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::System,
    };
    let result = engine.commit(meta, RulesSource::Rule(super::HIDEAWAY), vec![event]);
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
}

#[test]
fn hideaway_links_are_exact_for_concurrent_sources_and_exile_incarnations() {
    use crate::game::test_support::move_to_zone;
    use crate::state::{EffectKind, ObjectRole, RulesSource};
    let source = serde_json::json!({
        "oracle_id": SUBJECT, "name": "Generic Lifecycle Cache", "layout": "normal", "mana_cost": "{0}",
        "type_line": "Creature", "power": "2", "toughness": "1",
        "oracle_text": "Hideaway 4\nWhen this creature leaves the battlefield, put the exiled card into its owner's hand.",
        "keywords": ["Hideaway"],
    }).to_string();
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"hideaway-life-01"),
        &source,
        &[SUBJECT; 16],
        &[SUBJECT; 16],
        2,
    );
    let a = PlayerId(1);
    let hand = engine.location(ZoneKind::Hand, Some(a));
    let spells = engine.objects_in(hand).to_vec();
    let mut driver = Driver::new();
    let mut abilities = Vec::new();
    for spell in spells {
        driver.commit(&mut engine, a, MagicCommand::CastSpell { object: spell });
        let choice = loop {
            match driver.pass_holder(&mut engine) {
                MagicOutcome::SuspendedObjectChoice(choice) => break choice,
                MagicOutcome::Committed(_) => {}
                other => panic!("entry: {other:?}"),
            }
        };
        let stack = *engine.stack_objects().last().unwrap();
        let ObjectRole::StackAbility(ability) = &engine.state.objects().get(stack).unwrap().role
        else {
            panic!("entry ability");
        };
        abilities.push(ability.clone());
        driver.commit(
            &mut engine,
            a,
            MagicCommand::ChooseObject {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                object: choice.candidates[0],
            },
        );
    }
    let (_, first) = super::return_plan(&engine, &abilities[0]).unwrap();
    let (_, second) = super::return_plan(&engine, &abilities[1]).unwrap();
    assert_eq!(first.len(), 1);
    assert_eq!(second.len(), 1);
    let exile = engine.location(ZoneKind::Exile, None);
    let linked = engine.objects_in(exile).to_vec();
    assert_eq!(linked.len(), 2);
    let old = linked[0];
    move_to_zone(
        &mut engine,
        old,
        ZoneKind::Hand,
        Some(a),
        ObjectRole::ZoneCard,
        100,
    );
    let moved = *engine.objects_in(hand).last().unwrap();
    move_to_zone(
        &mut engine,
        moved,
        ZoneKind::Exile,
        None,
        ObjectRole::ZoneCard,
        101,
    );
    assert!(
        super::return_plan(&engine, &abilities[0])
            .unwrap()
            .1
            .is_empty()
    );
    assert_eq!(
        super::return_plan(&engine, &abilities[1]).unwrap().1.len(),
        1
    );
    let RulesSource::Object(crate::state::ObjectReference::Live(source)) =
        engine.state.active_effects().find(|(_, effect)| {
            effect.source == RulesSource::Object(abilities[1].source.clone())
                && matches!(&effect.kind, EffectKind::Query(query) if query.query == super::HIDEAWAY)
        }).unwrap().1.source else { panic!("live source"); };
    move_to_zone(
        &mut engine,
        source,
        ZoneKind::Hand,
        Some(a),
        ObjectRole::ZoneCard,
        102,
    );
    let effect = engine
        .state
        .active_effects()
        .find(|(_, effect)| {
            matches!(&effect.kind, EffectKind::Query(query) if query.query == super::HIDEAWAY)
                && effect.source != RulesSource::Object(abilities[0].source.clone())
        })
        .unwrap()
        .1;
    let RulesSource::Object(departed) = &effect.source else {
        panic!("departed source");
    };
    assert!(matches!(
        departed,
        crate::state::ObjectReference::LastKnown(_)
    ));
    abilities[1].source = departed.clone();
    assert_eq!(
        super::return_plan(&engine, &abilities[1]).unwrap().1.len(),
        1
    );
    let reentered = *engine.objects_in(hand).last().unwrap();
    let role = crate::game::actions::permanent(a, engine.state.next_timestamp, false);
    move_to_zone(
        &mut engine,
        reentered,
        ZoneKind::Battlefield,
        None,
        role,
        103,
    );
    let new_source = *engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .last()
        .unwrap();
    let mut fresh = abilities[1].clone();
    fresh.source = crate::state::ObjectReference::Live(new_source);
    assert!(super::return_plan(&engine, &fresh).unwrap().1.is_empty());
    assert_eq!(
        super::return_plan(&engine, &abilities[1]).unwrap().1.len(),
        1
    );
    driver.checkpoint(&engine);
}
