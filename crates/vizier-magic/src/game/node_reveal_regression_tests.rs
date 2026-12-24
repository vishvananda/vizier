//! Reproducer for knowledge lost when a revealed library card enters a hand.
use super::test_support::{Driver, assert_recipient_roots, object_in};
use crate::state::{MagicEventKind, ZoneKind};
use crate::{AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

const PLAYER: PlayerId = PlayerId(1);
const OTHER: &str = "00000000-0000-4000-8000-00000000f813";

fn shuffles(engine: &MagicEngine) -> usize {
    engine
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter(|event| matches!(event.kind, MagicEventKind::RegionShuffled(_)))
        .count()
}

#[test]
fn an_activated_search_reveals_the_selected_creature_before_moving_it() {
    const RELIC: &str = "00000000-0000-4000-8000-00000000f815";
    let relic = serde_json::json!({"oracle_id": RELIC, "name": "Search Relic", "layout": "normal", "mana_cost": "{0}", "type_line": "Artifact", "oracle_text": "{T}: Search your library for a creature card, reveal it, put it into your hand, then shuffle.", "keywords": []});
    let creature = serde_json::json!({"oracle_id": OTHER, "name": "Search Bear", "layout": "normal", "mana_cost": "{0}", "type_line": "Creature — Bear", "oracle_text": "", "power": "1", "toughness": "1", "keywords": []});
    let ruleset = vizier_content_magic_compiler::default_ruleset().unwrap();
    let grammar = vizier_content_magic_compiler::OracleGrammarCompiler::shared().unwrap();
    let source = serde_json::from_value(relic.clone()).unwrap();
    let (path, _) = grammar.compile_with_path(&source, &ruleset);
    assert!(matches!(
        path,
        vizier_content_magic_compiler::oracle_node::CompilePath::Node
    ));
    let pack = super::test_support::node_fixture_pack(&format!("{relic}\n{creature}"));
    let card = |oracle: &str, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner: PLAYER,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards = vec![
        card(RELIC, ZoneKind::Battlefield),
        card(OTHER, ZoneKind::Library),
    ];
    let mut engine = MagicEngine::new_puzzle(
        MatchId([0xe4; 16]),
        [0xe4; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    let source = object_in(&engine, None, ZoneKind::Battlefield, RELIC);
    driver.commit(
        &mut engine,
        PLAYER,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
    let decision = loop {
        match driver.pass_holder(&mut engine) {
            MagicOutcome::SuspendedObjectGroup(decision) => break decision,
            MagicOutcome::Committed(_) => (),
            other => panic!("expected library choice: {other:?}"),
        }
    };
    assert_eq!(decision.candidates.len(), 1);
    let old = decision.candidates[0];
    assert!(decision.choose(vec![source]).is_none());
    let invalid = MagicCommand::ChooseObjectGroup {
        decision_id: decision.id,
        decision_revision: decision.expected_revision,
        objects: vec![source],
    };
    assert_eq!(
        driver.submit(&mut engine, PLAYER, invalid, String::new()),
        MagicOutcome::Rejected(crate::CommandRejection::IllegalObjectDecision)
    );
    assert_eq!(engine.pending_object_group_decision().unwrap(), decision);
    driver.checkpoint(&engine);
    driver.commit(&mut engine, PLAYER, decision.choose(vec![old]).unwrap());
    let found = object_in(&engine, Some(PLAYER), ZoneKind::Hand, OTHER);
    assert_ne!(old, found);
    assert!(
        engine
            .batches()
            .iter()
            .flat_map(|batch| &batch.events)
            .any(|event| {
                matches!(&event.kind, MagicEventKind::ObjectKnowledgeGranted { viewer, grants, .. }
            if *viewer == PlayerId(2) && grants.iter().any(|grant| grant.object == old))
            }),
        "opponent was shown the library incarnation"
    );
    assert_eq!(shuffles(&engine), 1);
    assert!(
        engine
            .rules_query()
            .object_knowledge(PlayerId(2), found)
            .contains(crate::state::KnowledgeMask::DEFINITION)
    );
    assert_recipient_roots(&engine);
}

/// Fresh reveal facts carry only their actual viewers; a look, an intervening
/// shuffle, and a move elsewhere do not create a hand disclosure.
#[test]
fn reveal_continuity_respects_viewers_and_concealment() {
    use crate::state::{
        CauseRef, KnowledgeMask, LibraryEdit, ObjectRole, RegionPlacement, ResolutionMutation,
        RuleTag, RulesSource, ZoneChangeRequest,
    };
    let creature = serde_json::json!({"oracle_id": OTHER, "name": "Search Bear", "layout": "normal", "mana_cost": "{0}", "type_line": "Creature — Bear", "oracle_text": "", "power": "1", "toughness": "1", "keywords": []});
    let pack = super::test_support::oracle_fixture_pack(&creature.to_string());
    let id = pack.id_for_oracle(OTHER).unwrap();
    let engine = MagicEngine::new_puzzle(
        MatchId([0xe5; 16]),
        [0xe5; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: (0..2)
                .map(|_| PuzzleCard {
                    definition: id,
                    owner: PLAYER,
                    zone: ZoneKind::Library,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                })
                .collect(),
        },
    )
    .unwrap();
    let old = object_in(&engine, Some(PLAYER), ZoneKind::Library, OTHER);
    let source = RulesSource::Rule(RuleTag(701_020));
    for (viewer, reveal, shuffle, destination, expect_known) in [
        (PlayerId(2), true, false, ZoneKind::Hand, true),
        (PlayerId(1), true, false, ZoneKind::Hand, false),
        (PlayerId(2), false, false, ZoneKind::Hand, false),
        (PlayerId(2), true, true, ZoneKind::Hand, false),
    ] {
        let mut grants =
            super::knowledge::objects_mutations(engine.rules_query(), &source, &[viewer], &[old])
                .unwrap();
        let marker = if reveal {
            ResolutionMutation::RevealKnowledge(grants)
        } else {
            for grant in &mut grants {
                super::knowledge::record_observation(
                    grant,
                    viewer,
                    crate::state::CardObservation::Looked,
                );
            }
            ResolutionMutation::Events(grants)
        };
        let mut steps = vec![marker];
        if shuffle {
            steps.push(ResolutionMutation::Library(LibraryEdit::shuffle(PLAYER)));
        }
        steps.push(ResolutionMutation::ZoneChanges(vec![
            ZoneChangeRequest::move_to(
                old,
                engine.state.active_game_id(),
                engine.location(destination, Some(PLAYER)),
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            ),
        ]));
        let (state, events) = engine
            .preview_initial_mutations(
                &engine.state,
                source.clone(),
                CauseRef::Rule(RuleTag(701_020)),
                steps,
            )
            .unwrap();
        let successor = events
            .iter()
            .find_map(|event| match &event.kind {
                MagicEventKind::ZoneChanged(batch) => batch
                    .transitions
                    .iter()
                    .find(|transition| transition.old_object == old)
                    .and_then(|transition| transition.successors.first())
                    .map(|successor| successor.object.id),
                _ => None,
            })
            .unwrap();
        let query = engine.query_environment().query(&state);
        let known = query.object_knowledge(PlayerId(2), successor);
        assert_eq!(
            known.contains(KnowledgeMask::DEFINITION),
            expect_known,
            "viewer={viewer:?}, reveal={reveal}, shuffle={shuffle}"
        );
        assert!(!known.contains(KnowledgeMask::POSITION));
        assert!(!known.contains(KnowledgeMask::ORDER));
    }
    // A simultaneous hidden arrival makes the new handles ambiguous.
    let other = engine
        .objects_in(engine.location(ZoneKind::Library, Some(PLAYER)))
        .iter()
        .copied()
        .find(|object| *object != old)
        .unwrap();
    let grants =
        super::knowledge::objects_mutations(engine.rules_query(), &source, &[PlayerId(2)], &[old])
            .unwrap();
    let moves = [old, other].map(|object| {
        ZoneChangeRequest::move_to(
            object,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Hand, Some(PLAYER)),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )
    });
    let (_, events) = engine
        .preview_initial_mutations(
            &engine.state,
            source.clone(),
            CauseRef::Rule(RuleTag(701_020)),
            vec![
                ResolutionMutation::RevealKnowledge(grants),
                ResolutionMutation::ZoneChanges(moves.to_vec()),
            ],
        )
        .unwrap();
    assert!(!events.iter().any(|event| matches!(&event.kind,
        MagicEventKind::ObjectKnowledgeGranted { viewer, grants, .. }
        if *viewer == PlayerId(2) && grants.iter().any(|grant| grant.object != old))));

    // The actual transition may redirect or retire the old incarnation. Do
    // not invent a hand successor for either outcome (rule 400.7).
    for request in [
        ZoneChangeRequest::move_to(
            old,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Exile, None),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        ),
        ZoneChangeRequest::retire(old),
    ] {
        let grants = super::knowledge::objects_mutations(
            engine.rules_query(),
            &source,
            &[PlayerId(2)],
            &[old],
        )
        .unwrap();
        let (_, events) = engine
            .preview_initial_mutations(
                &engine.state,
                source.clone(),
                CauseRef::Rule(RuleTag(701_020)),
                vec![
                    ResolutionMutation::RevealKnowledge(grants),
                    ResolutionMutation::ZoneChanges(vec![request]),
                ],
            )
            .unwrap();
        let transitions = events
            .iter()
            .filter_map(|event| match &event.kind {
                MagicEventKind::ZoneChanged(batch) => Some(batch),
                _ => None,
            })
            .flat_map(|batch| &batch.transitions)
            .collect::<Vec<_>>();
        assert_eq!(transitions.len(), 1);
        assert_eq!(transitions[0].old_object, old);
        assert!(transitions[0].successors.len() <= 1);
        assert!(!events.iter().any(|event| matches!(&event.kind,
            MagicEventKind::ObjectKnowledgeGranted { viewer, grants, .. }
            if *viewer == PlayerId(2) && grants.iter().any(|grant| grant.object != old))));
    }
}
