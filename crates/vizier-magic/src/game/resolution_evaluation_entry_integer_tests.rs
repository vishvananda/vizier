use super::*;
use crate::game::command::{BoundaryPlan, initial_mutations};
use crate::state::{
    MagicEventKind, ObjectReference, Representation, RuleTag, RulesSource, TargetRef, ZoneKind,
};

pub(in crate::game) fn frozen_entries_share_the_integer_declaration() {
    effect_entry_chooses_once_and_replays();
    concurrent_entries_keep_separate_answers();
    let text = "Read ahead\nI — You gain 1 life.\nII — You gain 2 life.\nIII — You gain 3 life.";
    let (engine, _, subject) =
        crate::game::saga::tests::entry_variants::setup(text, ZoneKind::Graveyard);
    let mut movement = crate::game::zone_move::plan(
        engine.rules_query(),
        &TargetRef::Object(subject),
        engine.location(ZoneKind::Battlefield, None),
        PlayerId(2),
    )
    .unwrap()
    .unwrap();
    // The entrant's controller answers even when the resolving host belongs to another player.
    let mut plan = BoundaryPlan::default();
    plan.zone_change_batches.push(vec![movement.clone()]);
    let request = freeze_initial(&engine, initial_mutations(plan), true, &[])
        .unwrap()
        .err()
        .unwrap();
    let choice = next(&engine, &request).unwrap().unwrap();
    assert_eq!(choice.player, PlayerId(2));
    assert_eq!(
        choice.declaration.slot,
        vizier_content_magic::read_ahead::CHAPTER_SLOT
    );
    assert_eq!(bounds(&choice).minimum.get(), 1);
    assert_eq!(bounds(&choice).maximum.get(), 3);
    let designation =
        crate::game::entry_stored_integer::designation(&engine, choice.declaration.slot, 2.into());
    EntryOperand::Move(&mut movement)
        .answer(&engine, &choice, designation.clone())
        .unwrap();
    let initial = InitialPlan {
        lifelink: Vec::new(),
        mutations: vec![ResolutionMutation::ZoneChanges(vec![movement])],
        mana_activations: Vec::new(),
    };
    let (state, events) = engine
        .preview_initial_mutations(
            &engine.state,
            RulesSource::Rule(RuleTag(714)),
            CauseRef::Command(vizier_core::ClientCommandId(1)),
            initial.mutations,
        )
        .unwrap();
    let objects = state.objects();
    let entered = objects
        .iter()
        .map(|(_, object)| object)
        .find(|object| object.location == engine.location(ZoneKind::Battlefield, None))
        .unwrap();
    assert_eq!(entered.designations, vec![designation]);
    assert_eq!(entered.counters[&crate::game::saga::LORE_COUNTER].get(), 2);
    assert!(!events.is_empty());

    // Created copies use their copied abilities and retain the same designation.
    let mut created = entered.clone();
    let values = crate::state::derive_copiable_values(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        subject,
    )
    .unwrap();
    let Representation::CardLike(card) = &mut created.representation else {
        panic!("card");
    };
    card.copy = Some(Box::new(crate::state::CopyState {
        copiable: values,
        copied_from: ObjectReference::Live(subject),
        creator: None,
        established_at: engine.state.next_timestamp,
        beneath: Vec::new(),
        other_face: None,
        other_face_nonmodal: false,
    }));
    let copy_choice = EntryOperand::Created(&mut created)
        .choice(&engine)
        .unwrap()
        .unwrap();
    let selected = crate::game::entry_stored_integer::designation(
        &engine,
        copy_choice.declaration.slot,
        3.into(),
    );
    created.designations.clear();
    EntryOperand::Created(&mut created)
        .answer(&engine, &copy_choice, selected.clone())
        .unwrap();
    assert_eq!(created.counters[&crate::game::saga::LORE_COUNTER].get(), 3);
    assert_eq!(created.designations, vec![selected]);
    let mut copied_state = state.clone();
    *copied_state.objects_mut().get_mut(created.id).unwrap() = created.clone();
    let mut creation = events.last().unwrap().clone();
    creation.kind = MagicEventKind::ObjectCreated {
        object: Box::new(created.clone()),
        placement: crate::state::RegionPlacement::Top,
    };
    let mut observed = Vec::new();
    crate::game::saga::collect_triggers(
        &copied_state,
        engine.query_environment(),
        &creation,
        &mut observed,
    )
    .unwrap();
    assert_eq!(observed.len(), 1);
    assert_eq!(observed[0].source, ObjectReference::Live(created.id));
    assert_eq!(
        observed[0].ability.trigger.as_ref().unwrap().event,
        vizier_content_magic::TriggerEventKind::SagaChapter(3)
    );
    let mut plan = BoundaryPlan::default();
    plan.before.push(MagicEventKind::ObjectCreated {
        object: Box::new(created),
        placement: crate::state::RegionPlacement::Top,
    });
    assert!(
        freeze_initial(&engine, initial_mutations(plan), true, &[])
            .unwrap()
            .is_err()
    );

    let (ordinary, _, source) = crate::game::saga::tests::entry_variants::setup(
        "I — You gain 1 life.\nII — You gain 2 life.",
        ZoneKind::Graveyard,
    );
    let mut plan = BoundaryPlan::default();
    plan.zone_change_batches.push(vec![
        crate::game::zone_move::plan(
            ordinary.rules_query(),
            &TargetRef::Object(source),
            ordinary.location(ZoneKind::Battlefield, None),
            PlayerId(1),
        )
        .unwrap()
        .unwrap(),
    ]);
    assert!(
        freeze_initial(&ordinary, initial_mutations(plan), true, &[])
            .unwrap()
            .is_ok()
    );
}

pub(in crate::game) fn effect_entry_pending()
-> (MagicEngine, crate::game::test_support::Driver, ObjectId) {
    use crate::game::test_support::Driver;
    use crate::{CardPack, PuzzleCard, PuzzleSetup, Target};
    let saga = serde_json::json!({"oracle_id": "00000000-0000-4000-8000-000000000714",
        "name": "Generic Revival Saga", "layout": "saga", "type_line": "Enchantment Creature — Saga",
        "power": "1", "toughness": "3", "oracle_text": "Read ahead\nI — You gain 1 life.\nII — You gain 2 life.\nIII — You gain 3 life."});
    let revival = serde_json::json!({"oracle_id": "00000000-0000-4000-8000-000000000715",
        "name": "Generic Revival", "layout": "normal", "type_line": "Sorcery", "mana_cost": "{0}",
        "oracle_text": "Return target creature card from your graveyard to the battlefield."});
    let pack = CardPack::from_json_lines(&format!("{saga}\n{revival}")).unwrap();
    let cards = [
        ("00000000-0000-4000-8000-000000000714", ZoneKind::Graveyard),
        ("00000000-0000-4000-8000-000000000715", ZoneKind::Hand),
    ]
    .into_iter()
    .map(|(id, zone)| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner: PlayerId(1),
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect();
    let mut engine = MagicEngine::new_puzzle(
        vizier_core::MatchId([71; 16]),
        [14; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let subject = engine.objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))[0];
    let spell = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    driver.cast_target(&mut engine, PlayerId(1), spell, Target::Object(subject));
    assert!(matches!(
        driver.pass_holder(&mut engine),
        MagicOutcome::Committed(_)
    ));
    let outcome = driver.pass_holder(&mut engine);
    let MagicOutcome::SuspendedVariables(choice) = outcome else {
        panic!("entry choice: {outcome:?}");
    };
    assert_eq!(choice.player, PlayerId(1));
    (engine, driver, subject)
}

fn effect_entry_chooses_once_and_replays() {
    let (mut engine, mut driver, subject) = effect_entry_pending();
    let choice = engine.pending_variable_decision().unwrap();
    driver.checkpoint(&engine);
    let cursor = engine.in_flight.as_ref().unwrap();
    public_history(&engine, cursor).expect("public entry rebuild");
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .is_empty()
    );
    driver.commit(
        &mut engine,
        choice.player,
        choice.choose(VariableId(0), 2.into()).unwrap(),
    );
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
            .iter()
            .all(|id| *id != subject)
    );
    driver.resolve(&mut engine);
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 22);
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Stack, None))
            .is_empty()
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .len(),
        1
    );
    assert!(matches!(
        engine
            .state
            .objects()
            .get(engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0])
            .unwrap()
            .role,
        crate::state::ObjectRole::Permanent(_)
    ));
}

fn concurrent_entries_keep_separate_answers() {
    let text = "Read ahead\nI — You gain 1 life.\nII — You gain 2 life.\nIII — You gain 3 life.";
    let (engine, _, _) =
        crate::game::saga::tests::entry_variants::setup_many(text, ZoneKind::Graveyard, 2);
    let mut plan = BoundaryPlan::default();
    let subjects = engine.objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))));
    plan.zone_change_batches.push(
        subjects
            .iter()
            .map(|object| {
                crate::game::zone_move::plan(
                    engine.rules_query(),
                    &TargetRef::Object(*object),
                    engine.location(ZoneKind::Battlefield, None),
                    PlayerId(1),
                )
                .unwrap()
                .unwrap()
            })
            .collect(),
    );
    let mut request = freeze_initial(&engine, initial_mutations(plan), true, &[])
        .unwrap()
        .err()
        .unwrap();
    assert_eq!(
        next(&engine, &request).unwrap().unwrap().object,
        subjects[0]
    );
    answer(&engine, &mut request, 2.into()).unwrap();
    assert_eq!(
        next(&engine, &request).unwrap().unwrap().object,
        subjects[1]
    );
    assert!(answer(&engine, &mut request, 4.into()).is_err());
    answer(&engine, &mut request, 1.into()).unwrap();
    assert!(next(&engine, &request).unwrap().is_none());
    let (state, _) = engine
        .preview_initial_mutations(
            &engine.state,
            RulesSource::Rule(RuleTag(714)),
            CauseRef::Command(vizier_core::ClientCommandId(1)),
            request.mutations,
        )
        .unwrap();
    let mut lore = state
        .objects()
        .iter()
        .filter(|(_, object)| object.location == engine.location(ZoneKind::Battlefield, None))
        .map(|(_, object)| object.counters[&crate::game::saga::LORE_COUNTER].get())
        .collect::<Vec<_>>();
    lore.sort_unstable();
    assert_eq!(lore, vec![1, 2]);
    for subject in subjects {
        assert!(state.objects().get(*subject).is_none());
    }
}

#[test]
fn concurrent_entry_choices_use_each_permanents_controller() {
    use crate::state::TypedValue;
    use crate::{CardPack, PuzzleCard, PuzzleSetup};
    use vizier_core::MatchId;

    let oracle = "00000000-0000-4000-8000-00000000a716";
    let source = serde_json::json!({
        "oracle_id": oracle, "name": "Generic Entry Opponent Artifact",
        "layout": "normal", "type_line": "Artifact", "mana_cost": "{0}",
        "oracle_text": "As this artifact enters, choose an opponent.",
    });
    let pack = CardPack::from_json_lines(&source.to_string()).unwrap();
    let definition = pack.id_for_oracle(oracle).unwrap();
    let owners = [PlayerId(1), PlayerId(2)];
    let engine = MagicEngine::new_puzzle(
        MatchId([72; 16]),
        [14; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: owners
                .iter()
                .map(|owner| PuzzleCard {
                    definition,
                    owner: *owner,
                    zone: ZoneKind::Graveyard,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                })
                .collect(),
        },
    )
    .unwrap();
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let mut plan = BoundaryPlan::default();
    plan.zone_change_batches.push(
        owners
            .iter()
            .map(|owner| {
                let subject =
                    engine.objects_in(engine.location(ZoneKind::Graveyard, Some(*owner)))[0];
                crate::game::zone_move::plan(
                    engine.rules_query(),
                    &TargetRef::Object(subject),
                    battlefield,
                    *owner,
                )
                .unwrap()
                .unwrap()
            })
            .collect(),
    );
    let mut request = freeze_initial(&engine, initial_mutations(plan), true, &[])
        .unwrap()
        .err()
        .unwrap();
    for (controller, opponent) in owners.into_iter().zip(owners.into_iter().rev()) {
        assert_eq!(values::stage(&engine, &request).unwrap().0, controller);
        values::answer(&engine, &mut request, &[Some(TypedValue::Player(opponent))]).unwrap();
    }
    assert!(values::stage(&engine, &request).is_none());
    let (state, _) = engine
        .preview_initial_mutations(
            &engine.state,
            RulesSource::Rule(RuleTag(714)),
            CauseRef::Command(vizier_core::ClientCommandId(1)),
            request.mutations,
        )
        .unwrap();
    let entrants = state
        .objects()
        .iter()
        .filter(|(_, object)| object.location == battlefield)
        .collect::<Vec<_>>();
    assert_eq!(entrants.len(), 2);
    for (object, state_object) in entrants {
        let crate::state::ObjectRole::Permanent(permanent) = &state_object.role else {
            panic!("battlefield entrant must be permanent");
        };
        let opponent = owners
            .into_iter()
            .find(|player| *player != permanent.base_controller)
            .unwrap();
        assert_eq!(
            crate::state::chosen_player(&state, object, 0),
            Some(opponent)
        );
    }
}

#[test]
fn meld_result_observes_rhythm_before_choosing_riot() {
    use crate::game::test_support::object_in;
    use crate::{CardPack, PuzzleCard, PuzzleSetup};
    let rhythm = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../vizier-content-magic-compiler/src/testdata/rhythm-riot-drafts/exact-sources.jsonl"
    ));
    let meld = include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cards/foundation-meld.jsonl"
    ));
    let pack = CardPack::from_json_lines(&format!("{rhythm}\n{meld}")).unwrap();
    let a = PlayerId(1);
    let b = PlayerId(2);
    for controller in [a, b] {
        let cards = [
            ("Rhythm of the Wild", a),
            ("Generic Meld Left", controller),
            ("Generic Meld Right", controller),
        ]
        .into_iter()
        .map(|(name, owner)| PuzzleCard {
            definition: pack.id_for_name(name).unwrap(),
            owner,
            zone: ZoneKind::Battlefield,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
        let engine = MagicEngine::new_puzzle(
            vizier_core::MatchId([95; 16]),
            [95; 32],
            pack.clone(),
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let left = object_in(
            &engine,
            None,
            ZoneKind::Battlefield,
            "00000000-0000-4000-8000-00000000de01",
        );
        let right = object_in(
            &engine,
            None,
            ZoneKind::Battlefield,
            "00000000-0000-4000-8000-00000000de02",
        );
        let requests = [left, right]
            .into_iter()
            .map(|id| {
                crate::state::ZoneChangeRequest::move_to(
                    id,
                    engine.state.active_game_id(),
                    engine.location(ZoneKind::Exile, None),
                    crate::state::RegionPlacement::Top,
                    crate::state::ObjectRole::ZoneCard,
                )
            })
            .collect();
        let mut meld = ConditionalZoneMovePlan::Meld {
            requests,
            result: pack.id_for_name("Generic Meld Result").unwrap(),
            controller,
            entry_designations: Vec::new(),
            attacking: None,
        };
        let choice = EntryOperandRef::Meld(&meld)
            .choice(&engine)
            .expect("meld choice preview");
        if controller == b {
            assert!(choice.is_none(), "opponent's meld is not granted Riot");
            continue;
        }
        let choice = choice.expect("melded creature under Rhythm receives Riot");
        assert_eq!(choice.player, a);
        assert_eq!(bounds(&choice).minimum.get(), 0);
        assert_eq!(bounds(&choice).maximum.get(), 1);
        let designation = crate::game::entry_stored_integer::designation(
            &engine,
            choice.declaration.slot,
            1.into(),
        );
        EntryOperand::Meld(&mut meld)
            .answer(&engine, &choice, designation)
            .unwrap();
        let (state, _) = engine
            .preview_initial_mutations(
                &engine.state,
                RulesSource::Rule(RuleTag(714)),
                CauseRef::Command(vizier_core::ClientCommandId(1)),
                vec![ResolutionMutation::ConditionalZoneMove(meld)],
            )
            .expect("stage physical join");
        let result = state
            .objects()
            .iter()
            .map(|(_, object)| object)
            .find(|object| {
                object
                    .representation
                    .card_like()
                    .and_then(crate::state::CardLikeRepresentation::card_definition)
                    == pack.id_for_name("Generic Meld Result")
                    && object.location == engine.location(ZoneKind::Battlefield, None)
            })
            .expect("melded permanent");
        assert_eq!(
            result
                .counters
                .get(&crate::game::PLUS_ONE_PLUS_ONE_COUNTER)
                .copied()
                .unwrap_or(GameInt::ZERO)
                .get(),
            1
        );
    }
}

#[test]
fn a_movement_without_a_continuation_refuses_an_open_question() {
    for (text, open) in [
        (
            "Read ahead\nI — You gain 1 life.\nII — You gain 2 life.\nIII — You gain 3 life.",
            true,
        ),
        ("I — You gain 1 life.\nII — You gain 2 life.", false),
    ] {
        let (engine, _, subject) =
            crate::game::saga::tests::entry_variants::setup(text, ZoneKind::Graveyard);
        let mut plan = BoundaryPlan::default();
        plan.zone_change_batches.push(vec![
            crate::game::zone_move::plan(
                engine.rules_query(),
                &TargetRef::Object(subject),
                engine.location(ZoneKind::Battlefield, None),
                PlayerId(1),
            )
            .unwrap()
            .unwrap(),
        ]);
        let mut mutations = initial_mutations(plan).mutations;
        let admitted = admit_unasked(&engine, &mut mutations);
        if open {
            assert_eq!(admitted, Err(EngineFault::UnsupportedSpellProgram));
        } else {
            assert_eq!(admitted, Ok(()));
        }
        assert!(!mutations.is_empty());
    }
}
