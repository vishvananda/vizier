use crate::game::evaluator::{RuntimeLookup, RuntimeQueries};
use crate::game::test_support::{engine_with_card_source_and_opening, move_to_zone, object_in};
use crate::state::{ObjectReference, ObjectRole, ZoneKind};
use vizier_core::{MatchId, PlayerId};

const SOURCE: &str = "00000000-0000-4000-8000-00000000ac02";
const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000ac02","name":"Generic Named Token Aura","layout":"normal","mana_cost":"{0}","type_line":"Enchantment — Aura","oracle_text":"Enchant land\nEnchanted land has \"{1}{G}, {T}: Create a Generic Goyf token.\" (It's a {1}{G} Lhurgoyf creature with \"Generic Goyf's power is equal to the number of card types among cards in all graveyards and its toughness is equal to that number plus 1.\")"}"#;

pub(crate) fn indirect_source_successors_remain_absent_in_recipient_roots() {
    use crate::game::test_support::{Driver, recipient_truth};
    let cards = concat!(
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000ac03","name":"Generic Returning Aura","layout":"normal","mana_cost":"{0}","type_line":"Enchantment — Aura","oracle_text":"Enchant Plains\nWhen enchanted Plains is put into a graveyard, you may return this card from your graveyard to your hand."}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000ac04","name":"Generic Plains","layout":"normal","mana_cost":"{0}","type_line":"Basic Land — Plains","oracle_text":""}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000ac05","name":"Generic Land Removal","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Destroy target land."}"#,
    );
    let aura = "00000000-0000-4000-8000-00000000ac03";
    let land = "00000000-0000-4000-8000-00000000ac04";
    let removal = "00000000-0000-4000-8000-00000000ac05";
    let deck = [aura, land, removal];
    let mut engine =
        engine_with_card_source_and_opening(MatchId([205; 16]), cards, &deck, &deck, 3);
    let player = PlayerId(1);
    let object = object_in(&engine, Some(player), ZoneKind::Hand, land);
    let role = crate::game::actions::permanent(player, engine.state.next_timestamp, false);
    move_to_zone(&mut engine, object, ZoneKind::Battlefield, None, role, 1);
    let land = object_in(&engine, None, ZoneKind::Battlefield, land);
    let mut driver = Driver::new();
    driver.next_command = 10;
    let object = object_in(&engine, Some(player), ZoneKind::Hand, aura);
    driver.cast_target(&mut engine, player, object, crate::Target::Object(land));
    driver.resolve(&mut engine);
    let object = object_in(&engine, Some(player), ZoneKind::Hand, removal);
    driver.cast_target(&mut engine, player, object, crate::Target::Object(land));
    for _ in 0..2 {
        assert!(matches!(
            driver.pass_holder(&mut engine),
            crate::MagicOutcome::Committed(_)
        ));
    }
    assert_eq!(engine.stack_objects().len(), 1);
    let grave = object_in(&engine, Some(player), ZoneKind::Graveyard, aura);
    move_to_zone(
        &mut engine,
        grave,
        ZoneKind::Hand,
        Some(player),
        ObjectRole::ZoneCard,
        200,
    );
    let hand = object_in(&engine, Some(player), ZoneKind::Hand, aura);
    move_to_zone(
        &mut engine,
        hand,
        ZoneKind::Graveyard,
        Some(player),
        ObjectRole::ZoneCard,
        201,
    );
    let source = |engine: &crate::MagicEngine| {
        let object = engine.stack_objects()[0];
        let ObjectRole::StackAbility(ability) = &engine.state.objects().get(object).unwrap().role
        else {
            panic!("return trigger");
        };
        ability.source.clone()
    };
    assert_eq!(
        engine.rules_query().immediate_successor(&source(&engine)),
        RuntimeLookup::Absent
    );
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).unwrap();
        let mut hypothesis = recipient_truth(&engine, &graph);
        // The captured graveyard occurrence has already departed again. It
        // needs a historical witness separate from the source's live physical
        // association; the later visit must satisfy neither old reference.
        for snapshot in &graph.snapshots {
            if matches!(
                snapshot.incarnation,
                crate::SemanticIncarnation::Departed(_)
            ) && !hypothesis.successors.contains_key(&snapshot.handle)
                && let Some(definition) = snapshot.representation.card_definition()
            {
                hypothesis
                    .retired_successors
                    .insert(snapshot.handle, definition);
            }
        }
        let Some(crate::SemanticObjectReference::Snapshot(handle)) =
            graph.stack[0].references.source
        else {
            panic!("retained source");
        };
        let incarnation = graph
            .snapshots
            .iter()
            .find(|row| row.handle == handle)
            .unwrap()
            .incarnation;
        hypothesis.indirect_successors.extend(
            graph
                .snapshots
                .iter()
                .filter(|row| row.incarnation == incarnation)
                .map(|row| row.handle),
        );
        let root = crate::MagicEngine::from_semantic_graph(
            MatchId([206; 16]),
            [206; 32],
            engine.card_pack().clone(),
            &graph,
            &hypothesis,
        )
        .unwrap();
        assert_eq!(root.semantic_reference_graph(viewer).unwrap(), graph);
        assert_eq!(
            root.rules_query().immediate_successor(&source(&root)),
            RuntimeLookup::Absent,
            "a root must not turn a later graveyard visit into the first departure"
        );
        let restored = crate::MagicEngine::from_serialization_record(
            engine.card_pack().clone(),
            root.serialization_record(),
        )
        .unwrap();
        assert_eq!(
            restored
                .rules_query()
                .immediate_successor(&source(&restored)),
            RuntimeLookup::Absent
        );

        assert!(
            matches!(
                root.rules_query().current_object(&source(&root)),
                RuntimeLookup::Present(_)
            ),
            "the physical association is retained for CurrentObject"
        );
        let mut direct_hypothesis = hypothesis.clone();
        direct_hypothesis.indirect_successors.clear();
        let direct = crate::MagicEngine::from_semantic_graph(
            MatchId([207; 16]),
            [207; 32],
            engine.card_pack().clone(),
            &graph,
            &direct_hypothesis,
        )
        .unwrap();
        assert!(matches!(
            direct.rules_query().immediate_successor(&source(&direct)),
            RuntimeLookup::Present(_)
        ));
        assert_eq!(
            direct.semantic_reference_graph(viewer).unwrap(),
            graph,
            "private movement history is not a recipient fact"
        );
        assert_ne!(
            root.state.rules_key(),
            direct.state.rules_key(),
            "different continuation behavior requires different search keys"
        );
        let mut invalid = hypothesis;
        invalid
            .indirect_successors
            .insert(crate::SemanticSnapshotHandle(u64::MAX));
        assert!(matches!(
            crate::MagicEngine::from_semantic_graph(
                MatchId([208; 16]),
                [208; 32],
                engine.card_pack().clone(),
                &graph,
                &invalid
            ),
            Err(crate::SimulationError::InvalidObservation)
        ));
    }
}

pub(crate) fn immediate_successor_is_exactly_one_departure_and_survives_checkpoint() {
    let mut engine =
        engine_with_card_source_and_opening(MatchId([202; 16]), CARDS, &[SOURCE], &[SOURCE], 1);
    let owner = Some(PlayerId(1));
    let original = object_in(&engine, owner, ZoneKind::Hand, SOURCE);
    let reference = ObjectReference::Live(original);
    assert_eq!(
        engine.rules_query().immediate_successor(&reference),
        RuntimeLookup::Absent
    );
    move_to_zone(
        &mut engine,
        original,
        ZoneKind::Graveyard,
        owner,
        ObjectRole::ZoneCard,
        1,
    );
    let successor = object_in(&engine, owner, ZoneKind::Graveyard, SOURCE);
    assert_eq!(
        engine.rules_query().immediate_successor(&reference),
        RuntimeLookup::Present(ObjectReference::Live(successor))
    );
    let retained = ObjectReference::LastKnown(
        engine
            .state
            .last_known
            .iter()
            .find(|(_, row)| row.object.id == original)
            .unwrap()
            .0,
    );
    let restored = crate::MagicEngine::from_serialization_record(
        engine.card_pack().clone(),
        engine.serialization_record(),
    )
    .unwrap();
    assert_eq!(
        restored.rules_query().immediate_successor(&retained),
        RuntimeLookup::Present(ObjectReference::Live(successor))
    );
    move_to_zone(
        &mut engine,
        successor,
        ZoneKind::Hand,
        owner,
        ObjectRole::ZoneCard,
        2,
    );
    let hand = object_in(&engine, owner, ZoneKind::Hand, SOURCE);
    move_to_zone(
        &mut engine,
        hand,
        ZoneKind::Graveyard,
        owner,
        ObjectRole::ZoneCard,
        3,
    );
    assert_eq!(
        engine.rules_query().immediate_successor(&retained),
        RuntimeLookup::Absent,
        "a second graveyard visit cannot satisfy the old return"
    );
    assert_eq!(
        engine
            .rules_query()
            .immediate_successor(&ObjectReference::Live(hand)),
        RuntimeLookup::Present(ObjectReference::Live(object_in(
            &engine,
            owner,
            ZoneKind::Graveyard,
            SOURCE
        )))
    );
}

pub(crate) fn named_token_mana_cost_reaches_value_devotion_targets_and_copy_values() {
    use crate::state::{MagicEventKind, RuleTag, RulesSource, derive_copiable_values};
    use vizier_content_magic::{
        NumberExpr, TargetComparison, TargetNumericComparison, TargetNumericValue, TargetObjectRole,
    };
    use vizier_core::{ActorId, ClientCommandId};
    let mut engine =
        engine_with_card_source_and_opening(MatchId([203; 16]), CARDS, &[SOURCE], &[SOURCE], 1);
    let source = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SOURCE);
    let definition = engine.pack.catalog().tokens[0].id;
    let events = crate::game::token_creation::plan(
        &engine,
        &ObjectReference::Live(source),
        PlayerId(1),
        definition,
        1,
    )
    .unwrap();
    let [MagicEventKind::ObjectCreated { object, .. }] = events.as_slice() else {
        panic!("one token");
    };
    let token = object.id;
    let meta = crate::MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(1),
        actor: ActorId(1),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::System,
    };
    assert!(matches!(
        engine.commit(meta, RulesSource::Rule(RuleTag(999)), events),
        crate::MagicOutcome::Committed(_)
    ));
    let query = engine.rules_query();
    let reference = ObjectReference::Live(token);
    let cost = query
        .object_reference_mana_cost(&reference)
        .expect("printed cost");
    assert_eq!(
        query.object_reference_mana_value(&reference),
        Some(2.into())
    );
    assert_eq!(
        crate::game::draw_life_count::devotion(query, PlayerId(1), 16).unwrap(),
        1
    );
    let values = derive_copiable_values(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        token,
    )
    .unwrap();
    assert_eq!(values.mana_cost, Some(cost));
    let mut bound = TargetNumericComparison {
        role: TargetObjectRole::Permanent,
        required_types: Vec::new(),
        value: TargetNumericValue::ManaValue,
        comparison: TargetComparison::Equal,
        operand: NumberExpr::Constant(2),
    };
    assert!(crate::game::query::numeric_target_matches(
        query, token, &bound, None
    ));
    bound.operand = NumberExpr::Constant(0);
    assert!(!crate::game::query::numeric_target_matches(
        query, token, &bound, None
    ));
}
