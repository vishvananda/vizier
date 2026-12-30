use super::test_support::{Driver, engine_with_card_source_and_opening, move_to_zone, object_in};
use crate::state::ZoneKind;
use vizier_core::{MatchId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-000000000001";
const SPELL: &str = "00000000-0000-4000-8000-000000000002";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000001","name":"Generic Fragile Subject","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"When this creature becomes the target of a spell or ability, sacrifice it.","power":"2","toughness":"5"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000002","name":"Generic Targeting Spell","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target creature gets +1/+1 until end of turn."}"#,
);

pub(crate) fn either_controller_targets_sacrifice_above_the_spell_and_checkpoint() {
    for caster in [PlayerId(1), PlayerId(2)] {
        let mut engine = engine_with_card_source_and_opening(
            MatchId([83; 16]),
            CARDS,
            &[SUBJECT, SPELL],
            &[SUBJECT, SPELL],
            2,
        );
        let subject = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SUBJECT);
        let role = super::actions::permanent(PlayerId(1), engine.state.next_timestamp, false);
        move_to_zone(&mut engine, subject, ZoneKind::Battlefield, None, role, 0);
        let subject = object_in(&engine, None, ZoneKind::Battlefield, SUBJECT);
        let spell = object_in(&engine, Some(caster), ZoneKind::Hand, SPELL);
        assert_recipient_roots_and_resolution(&engine);
        let mut driver = Driver::new();
        if caster == PlayerId(2) {
            driver.pass_holder(&mut engine);
        }
        driver.cast_target(&mut engine, caster, spell, crate::Target::Object(subject));
        assert_eq!(
            engine.stack_objects().len(),
            2,
            "sacrifice is a stacked trigger"
        );
        assert!(
            engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .contains(&subject)
        );
        assert_recipient_roots_and_resolution(&engine);
        driver.checkpoint(&engine);
        driver.pass_holder(&mut engine);
        driver.pass_holder(&mut engine);
        assert_eq!(
            engine.stack_objects().len(),
            1,
            "trigger resolves above the spell"
        );
        assert!(
            !engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .contains(&subject)
        );
        object_in(&engine, Some(PlayerId(1)), ZoneKind::Graveyard, SUBJECT);
        assert_recipient_roots_and_resolution(&engine);
        driver.checkpoint(&engine);
        driver.resolve(&mut engine);
        assert_recipient_roots_and_resolution(&engine);
        assert!(
            engine.stack_objects().is_empty(),
            "spell loses its only target"
        );
    }
}

/// Both recipients reconstruct the same typed source trigger and its successor.
fn assert_recipient_roots_and_resolution(engine: &crate::MagicEngine) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine
            .semantic_reference_graph(viewer)
            .expect("recipient graph");
        let hypothesis = super::test_support::recipient_truth(engine, &graph);
        let mut independent = crate::MagicEngine::from_semantic_graph(
            MatchId([84; 16]),
            [84; 32],
            engine.card_pack().clone(),
            &graph,
            &hypothesis,
        )
        .expect("independent recipient root");
        assert_eq!(
            independent
                .semantic_reference_graph(viewer)
                .expect("independent graph"),
            graph
        );
        let mut reference = engine.clone();
        for candidate in [&mut independent, &mut reference] {
            let mut driver = Driver::new();
            driver.next_command = 100;
            while !candidate.stack_objects().is_empty() {
                driver.resolve(candidate);
            }
        }
        assert_eq!(
            independent
                .semantic_reference_graph(viewer)
                .expect("resolved independent"),
            reference
                .semantic_reference_graph(viewer)
                .expect("resolved native")
        );
    }
}

#[test]
fn pending_sacrifices_bind_exact_incarnations_and_independent_sources() {
    for reenter in [false, true] {
        let mut engine = engine_with_card_source_and_opening(
            MatchId([85; 16]),
            CARDS,
            &[SUBJECT, SPELL, SPELL],
            &[SUBJECT, SPELL, SPELL],
            3,
        );
        let mut subjects = Vec::new();
        for player in [PlayerId(1), PlayerId(2)] {
            let subject = object_in(&engine, Some(player), ZoneKind::Hand, SUBJECT);
            let role = super::actions::permanent(player, engine.state.next_timestamp, false);
            move_to_zone(&mut engine, subject, ZoneKind::Battlefield, None, role, 0);
            let subject = engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .iter()
                .copied()
                .find(|object| engine.rules_query().controller(*object) == Some(player))
                .unwrap();
            subjects.push(subject);
        }
        let mut driver = Driver::new();
        for subject in &subjects {
            let spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SPELL);
            driver.cast_target(
                &mut engine,
                PlayerId(1),
                spell,
                crate::Target::Object(*subject),
            );
        }
        assert_eq!(engine.stack_objects().len(), 4);
        if reenter {
            move_to_zone(
                &mut engine,
                subjects[1],
                ZoneKind::Hand,
                Some(PlayerId(2)),
                crate::state::ObjectRole::ZoneCard,
                90,
            );
            let returned = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, SUBJECT);
            let role = super::actions::permanent(PlayerId(2), engine.state.next_timestamp, false);
            move_to_zone(&mut engine, returned, ZoneKind::Battlefield, None, role, 91);
            let fresh = engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .iter()
                .copied()
                .find(|object| *object != subjects[0])
                .unwrap();
            assert_ne!(subjects[1], fresh);
            subjects[1] = fresh;
        }
        assert_recipient_roots_and_resolution(&engine);
        driver.checkpoint(&engine);
        driver.resolve(&mut engine);
        let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
        assert!(
            battlefield.contains(&subjects[0]),
            "the other source's trigger has not resolved"
        );
        assert_eq!(
            battlefield.contains(&subjects[1]),
            reenter,
            "a pending sacrifice cannot follow a source across zones"
        );
        while !engine.stack_objects().is_empty() {
            driver.resolve(&mut engine);
        }
        assert!(
            !engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .contains(&subjects[0])
        );
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .contains(&subjects[1]),
            reenter
        );
        assert_recipient_roots_and_resolution(&engine);
    }
}

mod shared_target_choice {
    use super::super::test_support::{CARDS, Driver, MOUNTAIN, node_fixture_pack, object_in};
    use crate::state::{EvaluationRequest, MagicEventKind, ZoneKind, ZoneMoveReason};
    use crate::{
        MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, Target, TargetSelection,
    };
    use vizier_core::{MatchId, ObjectId, PlayerId};

    const RETRIBUTION: &str = "2c7b0034-7eb5-4950-b6dc-8e1d07d26899";
    const CREATURE: &str = "00000000-0000-4000-8000-00000000a901";
    const REMOVAL: &str = "00000000-0000-4000-8000-00000000a902";
    const CONTROL: &str = "00000000-0000-4000-8000-00000000a903";
    const SOURCE: &str = concat!(
        r#"{"oracle_id":"2c7b0034-7eb5-4950-b6dc-8e1d07d26899","name":"Retribution","layout":"normal","mana_cost":"{2}{R}{R}","type_line":"Sorcery","oracle_text":"Choose two target creatures controlled by the same opponent. That player chooses and sacrifices one of those creatures. Put a -1/-1 counter on the other."}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000a901","name":"Test Creature","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"3","toughness":"3","oracle_text":""}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000a902","name":"Test Removal","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Destroy target creature."}"#,
        "\n",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000a903","name":"Test Control","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Gain control of target creature until end of turn."}"#,
    );

    fn setup() -> (MagicEngine, Driver, Vec<ObjectId>) {
        let mountain = CARDS.lines().find(|line| line.contains(MOUNTAIN)).unwrap();
        let pack = node_fixture_pack(&format!("{SOURCE}\n{mountain}"));
        let caster = PlayerId(1);
        let opponent = PlayerId(2);
        let mut rows = vec![
            (RETRIBUTION, caster, ZoneKind::Hand),
            (CONTROL, caster, ZoneKind::Hand),
            (REMOVAL, opponent, ZoneKind::Hand),
            (CREATURE, opponent, ZoneKind::Battlefield),
            (CREATURE, opponent, ZoneKind::Battlefield),
        ];
        rows.extend(std::iter::repeat_n(
            (MOUNTAIN, caster, ZoneKind::Battlefield),
            4,
        ));
        for player in [caster, opponent] {
            rows.extend(std::iter::repeat_n(
                (MOUNTAIN, player, ZoneKind::Library),
                4,
            ));
        }
        let cards = rows
            .into_iter()
            .map(|(oracle, owner, zone)| crate::PuzzleCard {
                definition: pack.id_for_oracle(oracle).unwrap(),
                owner,
                zone,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            })
            .collect();
        let mut engine = MagicEngine::new_puzzle(
            MatchId(*b"shared-choice-01"),
            [1; 32],
            pack,
            &crate::PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        let creatures = engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .filter(|object| engine.controller(*object) == Some(opponent))
            .collect::<Vec<_>>();
        assert_eq!(creatures.len(), 2);
        let lands = engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .filter(|object| engine.controller(*object) == Some(caster))
            .collect::<Vec<_>>();
        assert_eq!(lands.len(), 4);
        for source in lands {
            driver.commit(
                &mut engine,
                caster,
                MagicCommand::ActivateManaAbility {
                    activation: ManaAbilityActivation {
                        source,
                        ability_ordinal: 0,
                        mana_kind: None,
                        sacrifice: None,
                        counters_removed: None,
                    },
                },
            );
        }
        let spell = object_in(&engine, Some(caster), ZoneKind::Hand, RETRIBUTION);
        let outcome = driver.submit(
            &mut engine,
            caster,
            MagicCommand::CastSpell { object: spell },
            String::new(),
        );
        let MagicOutcome::Suspended(decision) = outcome else {
            panic!("target choice: {outcome:?}")
        };
        let group = &decision.groups[0];
        assert!(
            creatures
                .iter()
                .all(|object| group.legal_targets.contains(&Target::Object(*object)))
        );
        driver.commit(
            &mut engine,
            caster,
            MagicCommand::ChooseTargets {
                decision_id: decision.id,
                decision_revision: decision.expected_revision,
                groups: vec![TargetSelection {
                    group_id: group.id,
                    targets: creatures.iter().copied().map(Target::Object).collect(),
                    divisions: Vec::new(),
                }],
            },
        );
        (engine, driver, creatures)
    }

    #[test]
    fn either_opponent_choice_keeps_the_other_target_after_sacrifice() {
        for selected in 0..2 {
            let (mut engine, mut driver, creatures) = setup();
            assert!(matches!(
                driver.pass_holder(&mut engine),
                MagicOutcome::Committed(_)
            ));
            let outcome = driver.pass_holder(&mut engine);
            assert!(matches!(outcome, MagicOutcome::Committed(_)));
            let choice = engine
                .pending_object_group_decision()
                .expect("opponent's object selection");
            driver.next_command = engine.pending_command_id().expect("resolution command").0;
            assert!(matches!(
                engine
                    .in_flight
                    .as_ref()
                    .and_then(|cursor| cursor.evaluation.as_ref())
                    .and_then(|evaluation| evaluation.requests.front()),
                Some(EvaluationRequest::PlayersObjectSelection(_))
            ));
            assert_eq!(choice.player, PlayerId(2));
            assert_eq!((choice.minimum, choice.maximum), (1, 1));
            assert_eq!(choice.candidates.len(), 2);
            assert!(
                creatures
                    .iter()
                    .all(|object| choice.candidates.contains(object))
            );
            assert!(choice.choose(vec![creatures[0], creatures[1]]).is_none());
            driver.checkpoint(&engine);
            driver.commit(
                &mut engine,
                PlayerId(2),
                choice.choose(vec![creatures[selected]]).unwrap(),
            );
            assert!(engine.batches().iter().flat_map(|batch| &batch.events).any(|event| {
                matches!(&event.kind, MagicEventKind::ZoneChanged(batch) if batch.transitions.iter().any(|transition| {
                    transition.old_object == creatures[selected] && transition.reason == ZoneMoveReason::Sacrifice
                }))
            }));
            let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
            assert!(!battlefield.contains(&creatures[selected]));
            let other = creatures[1 - selected];
            assert!(battlefield.contains(&other));
            assert_eq!(
                engine.state().objects().get(other).unwrap().counters
                    [&super::super::MINUS_ONE_MINUS_ONE_COUNTER]
                    .get(),
                1
            );
            object_in(&engine, Some(PlayerId(2)), ZoneKind::Graveyard, CREATURE);
        }
    }

    #[test]
    fn changing_one_targets_controller_leaves_only_the_other_to_be_sacrificed() {
        for changed in 0..2 {
            let (mut engine, mut driver, creatures) = setup();
            let control = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, CONTROL);
            driver.cast_target(
                &mut engine,
                PlayerId(1),
                control,
                Target::Object(creatures[changed]),
            );
            driver.resolve(&mut engine);
            assert_eq!(
                engine
                    .current_characteristics(creatures[changed])
                    .unwrap()
                    .controller,
                Some(PlayerId(1))
            );
            let remaining = creatures[1 - changed];
            assert_eq!(
                engine
                    .current_characteristics(remaining)
                    .unwrap()
                    .controller,
                Some(PlayerId(2))
            );

            // Only the opponent's target remains legal. Its controller has
            // exactly one possible choice, so the public choice is automatic.
            driver.resolve(&mut engine);
            let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
            assert!(battlefield.contains(&creatures[changed]));
            assert!(!battlefield.contains(&remaining));
            assert!(engine.batches().iter().flat_map(|batch| &batch.events).any(|event| {
                matches!(&event.kind, MagicEventKind::ZoneChanged(batch) if batch.transitions.iter().any(|transition| {
                    transition.old_object == remaining && transition.reason == ZoneMoveReason::Sacrifice
                }))
            }));
            assert!(
                !engine
                    .state()
                    .objects()
                    .get(creatures[changed])
                    .unwrap()
                    .counters
                    .contains_key(&super::super::MINUS_ONE_MINUS_ONE_COUNTER)
            );
            object_in(&engine, Some(PlayerId(2)), ZoneKind::Graveyard, CREATURE);
        }
    }

    #[test]
    fn one_remaining_legal_target_is_selected_without_another_target_to_counter() {
        let (mut engine, mut driver, creatures) = setup();
        assert!(matches!(
            driver.pass_holder(&mut engine),
            MagicOutcome::Committed(_)
        ));
        let removal = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, REMOVAL);
        driver.cast_target(
            &mut engine,
            PlayerId(2),
            removal,
            Target::Object(creatures[0]),
        );
        driver.resolve(&mut engine);
        assert!(
            !engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .contains(&creatures[0])
        );
        driver.resolve(&mut engine);
        assert!(
            !engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .contains(&creatures[1])
        );
        assert!(engine.batches().iter().flat_map(|batch| &batch.events).any(|event| {
            matches!(&event.kind, MagicEventKind::ZoneChanged(batch) if batch.transitions.iter().any(|transition| {
                transition.old_object == creatures[1] && transition.reason == ZoneMoveReason::Sacrifice
            }))
        }));
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(2))))
                .iter()
                .filter(|object| engine.card_definition(**object)
                    == engine.card_pack().id_for_oracle(CREATURE))
                .count(),
            2
        );
    }
}
