use super::*;
use crate::game::query::{RulesQuery, TargetingContext};
use crate::state::{CharacteristicError, FlowId, LastKnownId};
use vizier_content_magic::TargetPredicate;

#[cfg(not(target_arch = "wasm32"))]
#[path = "query_scope_boundary_tests.rs"]
mod boundary;

#[path = "query_scope_runtime_tests.rs"]
mod runtime;

#[path = "query_scope_effect_tests.rs"]
mod effects;

#[path = "query_scope_resolution_tests.rs"]
mod resolution;

#[path = "query_scope_observation_tests.rs"]
mod observation;

#[path = "query_scope_mana_tests.rs"]
mod mana;

#[path = "query_scope_action_tests.rs"]
mod action;

#[path = "query_scope_stack_tests.rs"]
mod stack;

#[path = "query_scope_payment_tests.rs"]
mod payment;

#[path = "query_scope_library_tests.rs"]
mod library;

fn known_id(engine: &MagicEngine, object: ObjectId) -> LastKnownId {
    engine
        .state
        .last_known
        .iter()
        .find_map(|(id, known)| (known.object.id == object).then_some(id))
        .unwrap()
}

#[test]
fn graveyard_grant_selector_checks_owner_zone_and_card_type() {
    use vizier_content_magic::{
        StaticControllerScope, StaticObjectRelation, StaticSelectorDefinition,
    };
    let mut engine = engine();
    let a = PlayerId(1);
    let b = PlayerId(2);
    let source = object_in(&engine, Some(a), ZoneKind::Hand, APE);
    let source = move_card(&mut engine, source, ZoneKind::Battlefield);
    let own = object_in(&engine, Some(a), ZoneKind::Hand, SOLDIER);
    let own = move_card(&mut engine, own, ZoneKind::Graveyard);
    let other = object_in(&engine, Some(b), ZoneKind::Hand, SOLDIER);
    let other = move_card(&mut engine, other, ZoneKind::Graveyard);
    let noncreature = object_in(&engine, Some(a), ZoneKind::Hand, BLESSING);
    let noncreature = move_card(&mut engine, noncreature, ZoneKind::Graveyard);
    let hand = object_in(&engine, Some(a), ZoneKind::Hand, SOLDIER);
    let creature = engine
        .pack
        .catalog()
        .registries
        .card_types
        .id_for("Creature")
        .unwrap();
    let selector = StaticSelectorDefinition {
        permanent_types: vec![creature],
        type_match: vizier_content_magic::StaticTypeMatch::Any,
        excluded_permanent_types: vec![],
        subtypes: vec![],
        supertype: None,
        color: None,
        color_negated: false,
        controller: StaticControllerScope::Any,
        tapped: None,
        source_tapped: None,
        object_filter: None,
        attacking: false,
        blocking: false,
        object_relation: StaticObjectRelation::CardsInSourceControllerGraveyard,
        predicate: None,
    };
    for (object, expected) in [
        (own, true),
        (other, false),
        (noncreature, false),
        (hand, false),
        (source, false),
    ] {
        let current = engine.current_characteristics(object).unwrap();
        assert_eq!(
            crate::state::characteristics::static_selector_matches(
                &engine.state,
                engine.pack.catalog(),
                &engine.characteristic_rules,
                (object, &current),
                (source, a),
                &selector,
            )
            .unwrap(),
            expected
        );
    }
    move_card(&mut engine, source, ZoneKind::Graveyard);
    let current = engine.current_characteristics(own).unwrap();
    assert!(
        !crate::state::characteristics::static_selector_matches(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            (own, &current),
            (source, a),
            &selector,
        )
        .unwrap()
    );
}

#[test]
fn battlefield_grant_is_available_only_to_own_graveyard_creature_cards() {
    use crate::game::test_support::{engine_with_card_source_and_opening, object_in};
    use vizier_content_magic::{AbilityZone, StaticControllerScope, StaticObjectRelation};
    const GRANT: &str = "00000000-0000-4000-8000-000000012198";
    const CREATURE: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
    const LAND: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
    let cards = [
        serde_json::json!({"oracle_id":GRANT,"name":"Generic Graveyard Speed Subject","layout":"normal","mana_cost":"{2}","type_line":"Creature","power":"2","toughness":"2","oracle_text":"Start your engines!\nMax speed — {3}, Exile this card from your graveyard: Draw a card.","keywords":["Start your engines!","Max speed"]}),
        serde_json::json!({"oracle_id":CREATURE,"name":"Ornithopter","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature — Thopter","oracle_text":"Flying","power":"0","toughness":"2","keywords":["Flying"]}),
        serde_json::json!({"oracle_id":LAND,"name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"({T}: Add {G}.)"}),
    ].map(|card| card.to_string()).join("\n");
    let deck = [GRANT, CREATURE, CREATURE, LAND];
    let mut engine =
        engine_with_card_source_and_opening(MatchId([165; 16]), &cards, &deck, &deck, 4);
    let mut catalog = engine.pack.catalog().clone();
    let creature_type = catalog.registries.card_types.id_for("Creature").unwrap();
    let grant = catalog
        .abilities
        .iter_mut()
        .find(|ability| !ability.static_contributions.is_empty())
        .unwrap();
    grant.active_zones.zones = vec![AbilityZone::Battlefield];
    let contribution = &mut grant.static_contributions[0];
    contribution.condition = None;
    contribution.selector.permanent_types = vec![creature_type];
    contribution.selector.controller = StaticControllerScope::Any;
    contribution.selector.object_relation = StaticObjectRelation::CardsInSourceControllerGraveyard;
    let hash = catalog.canonical_hash();
    engine.pack =
        CardPack::from_compiled_catalog(catalog, engine.pack.ruleset().clone(), hash).unwrap();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    let a = PlayerId(1);
    let b = PlayerId(2);
    let own = object_in(&engine, Some(a), ZoneKind::Hand, CREATURE);
    let own = move_card(&mut engine, own, ZoneKind::Graveyard);
    let other = object_in(&engine, Some(b), ZoneKind::Hand, CREATURE);
    let other = move_card(&mut engine, other, ZoneKind::Graveyard);
    let land = object_in(&engine, Some(a), ZoneKind::Hand, LAND);
    let land = move_card(&mut engine, land, ZoneKind::Graveyard);
    let still_in_hand = object_in(&engine, Some(a), ZoneKind::Hand, CREATURE);
    assert!(
        engine
            .effective_activated_abilities(own)
            .unwrap()
            .is_empty()
    );
    let ineligible = [other, land, still_in_hand];
    let before =
        ineligible.map(|object| engine.effective_activated_abilities(object).unwrap().len());
    let source = object_in(&engine, Some(a), ZoneKind::Hand, GRANT);
    let source = move_card(&mut engine, source, ZoneKind::Battlefield);
    assert_eq!(engine.effective_activated_abilities(own).unwrap().len(), 1);
    for (object, expected) in ineligible.into_iter().zip(before) {
        assert_eq!(
            engine.effective_activated_abilities(object).unwrap().len(),
            expected
        );
    }
    move_card(&mut engine, source, ZoneKind::Graveyard);
    assert!(
        engine
            .effective_activated_abilities(own)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn borrowed_queries_reject_foreign_live_and_historical_objects() {
    let mut engine = engine();
    let player = PlayerId(1);
    let source = object_in(&engine, Some(player), ZoneKind::Hand, BOLT);
    let parent_card = object_in(&engine, Some(player), ZoneKind::Hand, SOLDIER);
    let child_card = object_in(&engine, Some(player), ZoneKind::Hand, APE);
    let parent = engine.state.active_flow_address();
    let parent_card = move_card(&mut engine, parent_card, ZoneKind::Battlefield);
    let child = select_child(&mut engine);
    assert_eq!(parent.flow, child.flow, "flow IDs are game-local");
    let child_card = move_card(&mut engine, child_card, ZoneKind::Battlefield);
    let child_source = move_card(&mut engine, source, ZoneKind::Hand);
    let parent_known = known_id(&engine, source);
    let child_source = move_card(&mut engine, child_source, ZoneKind::Graveyard);
    let child_known = engine
        .state
        .last_known
        .iter()
        .find_map(|(id, known)| {
            (known.game == child.game
                && known.object.location == engine.location(ZoneKind::Hand, Some(player)))
            .then_some(id)
        })
        .unwrap();
    let parent_query = RulesQuery::for_flow(
        &engine.state,
        parent,
        &engine.pack,
        &engine.characteristic_rules,
    )
    .unwrap();
    let child_query = engine.rules_query();
    for (query, own, foreign, own_known, foreign_known) in [
        (
            parent_query,
            parent_card,
            child_card,
            parent_known,
            child_known,
        ),
        (
            child_query,
            child_card,
            parent_card,
            child_known,
            parent_known,
        ),
    ] {
        assert_eq!(query.owner(own), Some(player));
        assert_eq!(query.controller(own), Some(player));
        assert!(query.current_characteristics(own).is_ok());
        for checked in [false, true] {
            let mut scratch = query.characteristic_query(checked);
            assert_eq!(scratch.derive(own), query.current_characteristics(own));
            assert_eq!(
                scratch.derive(foreign),
                Err(CharacteristicError::UnknownObject)
            );
        }
        assert!(query.last_known(own_known).is_some());
        assert!(query.object(foreign).is_none());
        assert!(query.owner(foreign).is_none());
        assert!(query.controller(foreign).is_none());
        assert_eq!(
            query.current_controller(foreign),
            Err(CharacteristicError::UnknownObject)
        );
        assert_eq!(
            query.current_characteristics(foreign),
            Err(CharacteristicError::UnknownObject)
        );
        assert!(!query.continuously_controlled_since_turn_start(foreign, player));
        assert!(query.last_known(foreign_known).is_none());
        assert_eq!(
            query.object_has_permanent_type(foreign, vizier_content_magic::PermanentType::Creature),
            Err(crate::EngineFault::Characteristics)
        );
        assert!(!crate::game::query::object_has_type(
            query,
            foreign,
            engine.pack.creature_type()
        ));
        assert!(!crate::game::query::predicate_matches(
            query,
            &TargetPredicate::Permanent,
            player,
            None,
            &TargetRef::Object(foreign)
        ));
        for source in [
            ObjectReference::Live(foreign),
            ObjectReference::LastKnown(foreign_known),
        ] {
            runtime::assert_foreign_reference(query, &source);
            assert!(!query.allows_targeting(own, &source, TargetingContext::default()));
        }
        assert!(query.allows_targeting(
            own,
            &ObjectReference::LastKnown(own_known),
            TargetingContext::default()
        ));
    }
    assert!(
        child_query.object(source).is_none(),
        "zone-change generation is stale"
    );
    assert!(child_query.object(child_source).is_some());
    assert_eq!(
        RuntimeQueries::current_object(&parent_query, &ObjectReference::LastKnown(parent_known)),
        crate::game::evaluator::RuntimeLookup::Absent
    );
    assert_eq!(
        RuntimeQueries::current_object(&child_query, &ObjectReference::LastKnown(child_known)),
        crate::game::evaluator::RuntimeLookup::Present(ObjectReference::Live(child_source))
    );
    assert!(engine.object_owner(parent_card).is_none());
    for reference in [
        ObjectReference::Live(parent_card),
        ObjectReference::LastKnown(parent_known),
    ] {
        assert_eq!(
            RuntimeQueries::object_owner(&engine.rules_query(), &reference),
            None
        );
        assert_eq!(
            RuntimeQueries::object_controller(&engine.rules_query(), &reference),
            None
        );
        assert_eq!(
            RuntimeQueries::object_toughness(&engine.rules_query(), &reference),
            None
        );
        assert_eq!(
            RuntimeQueries::object_mana_value(&engine.rules_query(), &reference),
            None
        );
        assert_eq!(
            RuntimeQueries::object_is_token(&engine.rules_query(), &reference),
            None
        );
        assert_eq!(
            RuntimeQueries::object_is_attacking(&engine.rules_query(), &reference),
            None
        );
        assert_eq!(
            RuntimeQueries::object_stored_integer(&engine.rules_query(), &reference, 0, 7),
            None
        );
        assert!(!crate::game::query::target_matches_with_context(
            child_query,
            &TargetPredicate::Player,
            player,
            &reference,
            None,
            &TargetRef::Player(player),
            TargetingContext::default(),
        ));
    }
    assert_eq!(
        engine.current_characteristics(parent_card),
        Err(CharacteristicError::UnknownObject)
    );
    assert_eq!(
        engine.state.active_flow_address(),
        child,
        "reading a parent cannot retarget the scheduler"
    );
}

#[test]
fn borrowed_queries_require_a_live_game_and_current_flow_generation() {
    let engine = engine();
    let current = engine.state.active_flow_address();
    for address in [
        FlowAddress {
            game: GameInstanceId::from_index(99),
            ..current
        },
        FlowAddress {
            flow: FlowId::from_parts(current.flow.slot, current.flow.generation + 1),
            ..current
        },
    ] {
        assert!(
            RulesQuery::for_flow(
                &engine.state,
                address,
                &engine.pack,
                &engine.characteristic_rules
            )
            .is_err()
        );
    }
    let query = engine.rules_query();
    assert_eq!(query.address(), current);
    assert!(std::ptr::eq(
        query.active_game(),
        engine.state.active_instance()
    ));
    assert!(std::ptr::eq(
        query.active_flow(),
        engine.state.active_flow_context().unwrap().flow()
    ));
}

#[test]
fn mana_value_parity_uses_the_exact_live_or_retained_incarnation() {
    let mut engine = engine();
    let player = PlayerId(1);
    let odd = object_in(&engine, Some(player), ZoneKind::Hand, SOLDIER);
    let even = object_in(&engine, Some(player), ZoneKind::Hand, BLESSING);
    let land = object_in(&engine, Some(player), ZoneKind::Hand, FOREST);
    for (object, expected) in [(odd, true), (even, false), (land, false)] {
        assert_eq!(
            engine
                .rules_query()
                .object_reference_mana_value_is_odd(&ObjectReference::Live(object)),
            Some(expected)
        );
    }
    let battlefield = move_card(&mut engine, odd, ZoneKind::Battlefield);
    move_card(&mut engine, battlefield, ZoneKind::Graveyard);
    let retained = ObjectReference::LastKnown(known_id(&engine, battlefield));
    let query = engine.rules_query();
    assert_eq!(
        query.object_reference_mana_value_is_odd(&retained),
        Some(true)
    );
    assert_eq!(
        query.object_reference_mana_value_is_odd(&ObjectReference::Live(battlefield)),
        None,
        "a stale live incarnation must not be guessed from its successor"
    );
    assert_eq!(
        query.object_reference_mana_value_is_odd(&ObjectReference::LastKnown(
            LastKnownId::from_index(u32::MAX)
        )),
        None
    );
}

#[test]
fn odd_damage_source_matches_controller_and_retained_incarnation() {
    let mut engine = engine();
    let a = PlayerId(1);
    let b = PlayerId(2);
    let own = object_in(&engine, Some(a), ZoneKind::Hand, SOLDIER);
    let own = move_card(&mut engine, own, ZoneKind::Battlefield);
    let other = object_in(&engine, Some(b), ZoneKind::Hand, SOLDIER);
    let other = move_card(&mut engine, other, ZoneKind::Battlefield);
    let even = object_in(&engine, Some(a), ZoneKind::Hand, BLESSING);
    let even = move_card(&mut engine, even, ZoneKind::Battlefield);
    let zero = object_in(&engine, Some(a), ZoneKind::Hand, FOREST);
    let zero = move_card(&mut engine, zero, ZoneKind::Battlefield);
    {
        let query = engine.rules_query();
        for (source, expected) in [(own, true), (other, false), (even, false), (zero, false)] {
            assert_eq!(
                query.odd_damage_source_controlled_by(&ObjectReference::Live(source), a),
                Some(expected)
            );
        }
        assert_eq!(
            query.odd_damage_source_controlled_by(&ObjectReference::Live(other), b),
            Some(true)
        );
    }
    let crate::state::ObjectRole::Permanent(permanent) =
        &mut engine.state.objects_mut().get_mut(own).unwrap().role
    else {
        panic!("battlefield creature")
    };
    permanent.base_controller = b;
    assert_eq!(engine.rules_query().owner(own), Some(a));
    assert_eq!(
        engine
            .rules_query()
            .odd_damage_source_controlled_by(&ObjectReference::Live(own), b),
        Some(true),
        "controller, rather than owner, determines applicability"
    );
    move_card(&mut engine, own, ZoneKind::Graveyard);
    let query = engine.rules_query();
    let retained = ObjectReference::LastKnown(known_id(&engine, own));
    assert_eq!(
        query.odd_damage_source_controlled_by(&retained, a),
        Some(false)
    );
    assert_eq!(
        query.odd_damage_source_controlled_by(&retained, b),
        Some(true)
    );
    assert_eq!(
        query.odd_damage_source_controlled_by(&ObjectReference::Live(own), a),
        None
    );
    assert_eq!(
        query.odd_damage_source_controlled_by(
            &ObjectReference::LastKnown(LastKnownId::from_index(u32::MAX)),
            a
        ),
        None
    );
}
