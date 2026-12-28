//! The predicate of a selector reads the one candidate that it is asked
//! about, however many other permanents the battlefield holds.

use vizier_content_magic::{
    SelectionPredicateDefinition, StaticControllerScope, StaticObjectRelation,
    StaticSelectorDefinition, StaticTypeMatch, TargetPredicateInput,
};
use vizier_core::{MatchId, PlayerId};
use vizier_rules::{ObjectNumber, ObjectPredicate};

use crate::game::test_support::{engine_with_card_source_and_opening, move_batch_to_zone};
use crate::state::{DamageState, GameInt, ObjectRole, PermanentState, ZoneKind};

#[test]
fn one_candidate_is_read_beside_a_thousand_unrelated_permanents() {
    const THOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
    const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
    let cards = [
        serde_json::json!({"oracle_id":THOPTER,"name":"Ornithopter","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature — Thopter","oracle_text":"Flying","power":"0","toughness":"2","keywords":["Flying"]}),
        serde_json::json!({"oracle_id":BEAR,"name":"Grizzly Bears","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}),
    ]
    .map(|card| card.to_string())
    .join("\n");
    let mut deck = vec![BEAR; 1_000];
    deck.push(THOPTER);
    let mut engine =
        engine_with_card_source_and_opening(MatchId([166; 16]), &cards, &deck, &deck, 4);
    let a = PlayerId(1);
    let owned = [ZoneKind::Hand, ZoneKind::Library]
        .into_iter()
        .flat_map(|zone| engine.objects_in(engine.location(zone, Some(a))).to_vec())
        .collect::<Vec<_>>();
    let timestamp = engine.state.next_timestamp;
    let role = ObjectRole::Permanent(PermanentState {
        base_controller: a,
        controlled_since: timestamp,
        tapped: false,
        tap_state_epoch: timestamp,
        phased_out: false,
        damage: DamageState {
            marked: GameInt::ZERO,
            deathtouch_sources: Vec::new(),
            last_marked_at: None,
        },
        battlefield_timestamp: timestamp,
        last_declared_attacker_turn: None,
    });
    move_batch_to_zone(&mut engine, &owned, ZoneKind::Battlefield, None, role, 2);
    let permanents = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    // No card of this pack has such a selector, so the rules hold no pack.
    let pack = engine.pack.clone();
    std::sync::Arc::make_mut(&mut engine.characteristic_rules)
        .set_rule_host(std::sync::Arc::new(pack));
    let creature = engine
        .pack
        .catalog()
        .registries
        .card_types
        .id_for("Creature")
        .unwrap();
    let selector = StaticSelectorDefinition {
        permanent_types: vec![creature],
        type_match: StaticTypeMatch::Any,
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
        object_relation: StaticObjectRelation::Any,
        predicate: Some(Box::new(SelectionPredicateDefinition {
            predicate: ObjectPredicate::Colorless,
            inputs: vec![],
        })),
    };
    let source = permanents[0];
    let selected = permanents
        .iter()
        .filter(|object| {
            let current = engine.current_characteristics(**object).unwrap();
            crate::state::characteristics::static_selector_matches(
                &engine.state,
                engine.pack.catalog(),
                &engine.characteristic_rules,
                (**object, &current),
                (source, a),
                &selector,
            )
            .unwrap()
        })
        .count();
    assert_eq!(permanents.len(), 1_001);
    assert_eq!(selected, 1);
}

/// The member of a compared set can read an input. Two sources of one state
/// then compare with two sets, and each needs the bound of its own.
#[test]
fn a_set_that_reads_an_input_has_one_bound_for_each_value() {
    const THOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
    const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
    let cards = [
        serde_json::json!({"oracle_id":THOPTER,"name":"Ornithopter","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature — Thopter","oracle_text":"Flying","power":"0","toughness":"2","keywords":["Flying"]}),
        serde_json::json!({"oracle_id":BEAR,"name":"Grizzly Bears","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}),
    ]
    .map(|card| card.to_string())
    .join("\n");
    let mut engine = engine_with_card_source_and_opening(
        MatchId([167; 16]),
        &cards,
        &[BEAR; 8],
        &[THOPTER; 8],
        4,
    );
    let players = [PlayerId(1), PlayerId(2)];
    for (command, player) in (2..).zip(players) {
        let one = engine.objects_in(engine.location(ZoneKind::Hand, Some(player)))[..1].to_vec();
        let timestamp = engine.state.next_timestamp;
        let role = ObjectRole::Permanent(PermanentState {
            base_controller: player,
            controlled_since: timestamp,
            tapped: false,
            tap_state_epoch: timestamp,
            phased_out: false,
            damage: DamageState {
                marked: GameInt::ZERO,
                deathtouch_sources: Vec::new(),
                last_marked_at: None,
            },
            battlefield_timestamp: timestamp,
            last_declared_attacker_turn: None,
        });
        move_batch_to_zone(
            &mut engine,
            &one,
            ZoneKind::Battlefield,
            None,
            role,
            command,
        );
    }
    let pack = engine.pack.clone();
    std::sync::Arc::make_mut(&mut engine.characteristic_rules)
        .set_rule_host(std::sync::Arc::new(pack));
    let creature = engine
        .pack
        .catalog()
        .registries
        .card_types
        .id_for("Creature")
        .unwrap();
    let selector = StaticSelectorDefinition {
        permanent_types: vec![creature],
        type_match: StaticTypeMatch::Any,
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
        object_relation: StaticObjectRelation::Any,
        predicate: Some(Box::new(SelectionPredicateDefinition {
            predicate: ObjectPredicate::ExtremeAmongPresent {
                number: ObjectNumber::ManaValue,
                highest: true,
                member: Box::new(ObjectPredicate::ControlledBy(0)),
            },
            inputs: vec![TargetPredicateInput::Controller],
        })),
    };
    let permanents = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    assert_eq!(permanents.len(), 2);
    // Each creature has the greatest mana value among those of its own
    // controller, although one of the two has the smaller one.
    for player in players {
        let own = permanents
            .iter()
            .filter(|object| {
                let current = engine.current_characteristics(**object).unwrap();
                crate::state::characteristics::static_selector_matches(
                    &engine.state,
                    engine.pack.catalog(),
                    &engine.characteristic_rules,
                    (**object, &current),
                    (permanents[0], player),
                    &selector,
                )
                .unwrap()
            })
            .count();
        assert_eq!(own, 1, "{player:?}");
    }
}
