//! Cost payment and copy exceptions survive snapshots and source departure.
use super::test_support::{Driver, engine_with_card_source_and_opening, move_to_zone};
use super::{AbilityActivation, MagicCommand, MagicEngine};
use crate::state::{ObjectReference, ObjectRole, Representation, ZoneKind};
use vizier_core::{MatchId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-00000000eba2";

pub(super) fn exile_cost_and_copiable_exceptions_survive_resolution_and_checkpoint() {
    for subtype in ["Cat", "Zombie Cat"] {
        let source = format!(
            r#"{{"oracle_id":"{SUBJECT}","name":"Generic Embalmer","layout":"normal","mana_cost":"{{2}}{{U}}{{G}}","type_line":"Creature — {subtype}","oracle_text":"Flying\nEmbalm {{0}}","power":"3","toughness":"2","keywords":["Flying","Embalm"]}}"#
        );
        let mut engine = engine_with_card_source_and_opening(
            MatchId(*b"embalm-proof0001"),
            &source,
            &[SUBJECT; 12],
            &[SUBJECT; 12],
            3,
        );
        let hand = engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
            .to_vec();
        for (index, object) in hand[..2].iter().enumerate() {
            move_to_zone(
                &mut engine,
                *object,
                ZoneKind::Graveyard,
                Some(PlayerId(1)),
                ObjectRole::ZoneCard,
                index as u64 + 1,
            );
        }
        let mut driver = Driver {
            next_command: 10,
            restored: Vec::new(),
        };
        driver.enter_main(&mut engine);
        let grave = engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .to_vec();
        driver.checkpoint(&engine);
        recipient_roots(&engine);
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source: grave[0],
                    ability_ordinal: 1,
                },
            },
        );
        assert_eq!(
            engine.objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1)))),
            vec![grave[1]]
        );
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Exile, None))
                .len(),
            1
        );
        assert!(
            engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .is_empty()
        );
        driver.checkpoint(&engine);
        recipient_roots(&engine);
        driver.resolve(&mut engine);
        let token = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
        let values = engine.current_characteristics(token).unwrap();
        let catalog = engine.pack.catalog();
        assert_eq!(values.colors.bits(), 1);
        assert_eq!(values.power.unwrap().get(), 3);
        assert_eq!(values.toughness.unwrap().get(), 2);
        assert!(
            values
                .keywords
                .contains(&catalog.registries.keywords.id_for("Flying").unwrap())
        );
        let zombie = catalog.registries.subtypes.id_for("Zombie").unwrap();
        assert_eq!(
            values
                .type_line
                .subtypes
                .iter()
                .filter(|id| **id == zombie)
                .count(),
            1
        );
        assert!(
            values
                .type_line
                .subtypes
                .contains(&catalog.registries.subtypes.id_for("Cat").unwrap())
        );
        // The token retains the embalm ability, and no physical card's mana cost.
        assert_eq!(values.abilities.len(), 1);
        assert_eq!(
            engine
                .rules_query()
                .object_reference_mana_cost(&ObjectReference::Live(token)),
            None
        );
        assert_eq!(
            engine
                .rules_query()
                .object_reference_mana_value(&ObjectReference::Live(token))
                .unwrap()
                .get(),
            0
        );
        assert_numeric_mana_value(&engine, token, 0);
        let object = engine.state.active_object(token).unwrap();
        let Representation::CardLike(card) = &object.representation else {
            panic!("token");
        };
        let copied = card.copy.as_ref().unwrap().copiable.clone();
        let crate::state::CardSubstrate::Token { definition, .. } = card.top_component().substrate
        else {
            panic!("token substrate");
        };
        let events = super::token_creation::plan_copy_after(
            &engine,
            &ObjectReference::Live(token),
            PlayerId(2),
            definition,
            token,
            &[],
        )
        .unwrap();
        let [crate::state::MagicEventKind::ObjectCreated { object, .. }] = events.as_slice() else {
            panic!("copy event");
        };
        assert_eq!(
            object
                .representation
                .card_like()
                .unwrap()
                .copy
                .as_ref()
                .unwrap()
                .copiable,
            copied
        );
        let ordinary = super::token_creation::plan_copy_after(
            &engine,
            &ObjectReference::Live(token),
            PlayerId(2),
            definition,
            grave[1],
            &[],
        )
        .unwrap();
        let [crate::state::MagicEventKind::ObjectCreated { object, .. }] = ordinary.as_slice()
        else {
            panic!("ordinary copy event");
        };
        let ordinary_copy = ObjectReference::Live(object.id);
        let meta = driver.meta(&engine, PlayerId(1));
        assert!(matches!(
            engine.commit(
                meta,
                crate::state::RulesSource::Object(ObjectReference::Live(token)),
                ordinary
            ),
            super::MagicOutcome::Committed(_)
        ));
        let original_cost = engine
            .rules_query()
            .object_reference_mana_cost(&ObjectReference::Live(grave[1]));
        assert!(original_cost.is_some());
        assert_eq!(
            engine
                .rules_query()
                .object_reference_mana_cost(&ordinary_copy),
            original_cost
        );
        assert_eq!(
            engine
                .rules_query()
                .object_reference_mana_value(&ordinary_copy),
            Some(4.into())
        );
        assert_numeric_mana_value(&engine, object_id(&ordinary_copy), 4);
        assert_eq!(
            copied.mana_cost, None,
            "embalm changes the copied mana cost itself"
        );
        driver.checkpoint(&engine);
        recipient_roots(&engine);
    }
}

fn recipient_roots(engine: &MagicEngine) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine
            .semantic_reference_graph(viewer)
            .expect("embalm recipient graph");
        let hypothesis = super::test_support::recipient_truth(engine, &graph);
        let root = MagicEngine::from_semantic_graph(
            MatchId([93; 16]),
            [93; 32],
            engine.card_pack().clone(),
            &graph,
            &hypothesis,
        )
        .expect("embalm independent root");
        assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
    }
}

fn object_id(reference: &ObjectReference) -> vizier_core::ObjectId {
    let ObjectReference::Live(object) = reference else {
        panic!("live token")
    };
    *object
}

fn assert_numeric_mana_value(engine: &MagicEngine, token: vizier_core::ObjectId, expected: i64) {
    use vizier_content_magic::{
        NumberExpr, TargetComparison, TargetNumericComparison, TargetNumericValue, TargetObjectRole,
    };
    let mut comparison = TargetNumericComparison {
        role: TargetObjectRole::Permanent,
        required_types: vec![engine.pack.creature_type().unwrap()],
        value: TargetNumericValue::ManaValue,
        comparison: TargetComparison::LessThanOrEqual,
        operand: NumberExpr::Constant(2),
    };
    assert_eq!(
        super::query::numeric_target_matches(engine.rules_query(), token, &comparison, None),
        expected <= 2
    );
    comparison.operand = NumberExpr::Constant(expected);
    assert!(super::query::numeric_target_matches(
        engine.rules_query(),
        token,
        &comparison,
        None
    ));
}
