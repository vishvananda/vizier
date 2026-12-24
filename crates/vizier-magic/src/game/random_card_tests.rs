use super::*;
use vizier_core::DeterministicRng;

const GOBLIN_ARTISANS: &str = "ec85a375-fe38-4b11-af0e-f2b466181dd7";
const TEST_ARTIFACT: &str = "00000000-0000-4000-8000-000000000190";

fn cards() -> String {
    format!(
        "{CARDS}\n{}\n{}",
        r#"{"oracle_id":"ec85a375-fe38-4b11-af0e-f2b466181dd7","name":"Goblin Artisans","layout":"normal","mana_cost":"{R}","type_line":"Creature — Goblin Artificer","oracle_text":"{T}: Flip a coin. If you win the flip, draw a card. If you lose the flip, counter target artifact spell you control that isn't the target of an ability from another creature named Goblin Artisans.","power":"1","toughness":"1","keywords":[],"produced_mana":null}"#,
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000190","name":"Test Relic","layout":"normal","mana_cost":"{1}","type_line":"Artifact Creature — Golem","oracle_text":"","power":"1","toughness":"1","keywords":[],"produced_mana":null}"#,
    )
}

fn seed_for(match_id: MatchId, win: bool) -> [u8; 32] {
    (0_u8..=u8::MAX)
        .map(|byte| [byte; 32])
        .find(|seed| {
            DeterministicRng::new(match_id, *seed, 0)
                .uniform_index(2)
                .expect("binary outcome")
                .result
                == u64::from(win)
        })
        .expect("both binary outcomes are reachable")
}

fn setup(win: bool, artisan_count: usize) -> (MagicEngine, Driver, Vec<ObjectId>, ObjectId) {
    let pack = CardPack::from_json_lines(&cards()).expect("Goblin Artisans pack");
    let forest = pack.id_for_oracle(FOREST).expect("Forest");
    let artisan = pack
        .id_for_oracle(GOBLIN_ARTISANS)
        .expect("Goblin Artisans");
    let artifact = pack.id_for_oracle(TEST_ARTIFACT).expect("test artifact");
    let match_id = MatchId(*b"goblin-artisan-1");
    let mut first = vec![forest, forest, artifact];
    first.extend(std::iter::repeat_n(artisan, artisan_count));
    let opening = first.len() - 1;
    let mut engine = MagicEngine::new_with_opening_hands(
        match_id,
        seed_for(match_id, win),
        pack,
        [
            (PlayerId(1), first),
            (PlayerId(2), vec![forest; opening + 1]),
        ],
        opening,
    )
    .expect("Goblin Artisans match");
    let old_artisans = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
        .iter()
        .copied()
        .filter(|object| engine.card_definition(*object) == Some(artisan))
        .take(artisan_count)
        .collect::<Vec<_>>();
    assert_eq!(old_artisans.len(), artisan_count);
    let requests = old_artisans
        .iter()
        .copied()
        .map(|object| {
            ZoneChangeRequest::move_to(
                object,
                engine.state.root_game,
                engine.location(ZoneKind::Battlefield, None),
                RegionPlacement::Top,
                super::super::actions::permanent(PlayerId(1), engine.state.next_timestamp, false),
            )
        })
        .collect::<Vec<_>>();
    let batch = engine
        .zone_batch(&requests)
        .expect("artisan battlefield batch");
    let artisans = batch
        .transitions
        .iter()
        .map(|transition| transition.successors[0].object.id)
        .collect::<Vec<_>>();
    let outcome = engine.commit(
        MagicCommandMeta {
            match_id,
            command_id: ClientCommandId(0),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::System,
        },
        RulesSource::Rule(RuleTag(993)),
        vec![MagicEventKind::ZoneChanged(batch)],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    engine
        .state
        .instances
        .get_mut(engine.state.root_game)
        .expect("root game")
        .players
        .get_mut(&PlayerId(1))
        .expect("player one")
        .unlimited_mana = true;
    let artifact = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, TEST_ARTIFACT);
    engine.batches.clear();
    engine.idempotency.clear();
    engine.initial_state = crate::game::share_state(engine.state.clone());
    (engine, Driver::new(), artisans, artifact)
}

fn cast_and_activate(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    artisan: ObjectId,
    artifact: ObjectId,
) -> ObjectId {
    driver.commit(
        engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: artifact },
    );
    let spell = engine
        .stack_objects()
        .last()
        .copied()
        .expect("artifact spell");
    let outcome = driver.submit(
        engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source: artisan,
                ability_ordinal: 0,
            },
        },
        "activate Goblin Artisans".to_owned(),
    );
    let MagicOutcome::Suspended(decision) = outcome else {
        panic!("Goblin Artisans target: {outcome:?}")
    };
    assert_eq!(
        decision.groups[0].legal_targets,
        vec![Target::Object(spell)]
    );
    driver.commit(
        engine,
        PlayerId(1),
        decision
            .choose_single(Target::Object(spell))
            .expect("artifact target"),
    );
    spell
}

#[test]
fn goblin_artisans_random_branches_draw_or_counter_the_selected_artifact_spell() {
    for win in [false, true] {
        let (mut engine, mut driver, artisans, artifact) = setup(win, 1);
        let initial = engine.state.clone();
        let hand_before = engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
            .len();
        let spell = cast_and_activate(&mut engine, &mut driver, artisans[0], artifact);
        driver.pass_window(&mut engine);
        driver.call_heads(&mut engine);
        let recorded = engine
            .batches()
            .iter()
            .flat_map(|batch| &batch.events)
            .find_map(|event| match &event.kind {
                MagicEventKind::CalledCoinFlip(flip) => Some(flip.random.draw.result),
                _ => None,
            })
            .expect("random result event");
        assert_eq!(recorded, u64::from(win));
        if win {
            assert!(engine.state.objects().get(spell).is_some());
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
                    .len(),
                hand_before
            );
        } else {
            assert!(engine.state.objects().get(spell).is_none());
            assert_eq!(
                object_in(
                    &engine,
                    Some(PlayerId(1)),
                    ZoneKind::Graveyard,
                    TEST_ARTIFACT,
                ),
                ObjectId::from_parts(spell.slot, spell.generation + 1),
            );
        }
        assert_eq!(
            MagicEngine::production_replay(initial, engine.batches()).expect("artisan replay"),
            engine.state
        );
    }
}

#[test]
fn goblin_artisans_excludes_a_spell_already_targeted_by_another_artisan() {
    let (mut engine, mut driver, artisans, artifact) = setup(true, 2);
    let spell = cast_and_activate(&mut engine, &mut driver, artisans[0], artifact);
    let groups = engine.legal_target_groups_for_subject(
        super::super::in_flight::InFlightSubject::ActivatedAbility(crate::AbilityActivation {
            source: artisans[1],
            ability_ordinal: 0,
        }),
    );
    assert_eq!(groups.len(), 1);
    assert!(!groups[0].legal_targets.contains(&Target::Object(spell)));
}
