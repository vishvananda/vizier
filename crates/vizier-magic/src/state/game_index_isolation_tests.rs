use super::*;
use vizier_core::{MatchId, ObjectId};
use vizier_rules::{DurationCondition, DurationObject, DurationPlayer, ProposalKind};

#[path = "game_index_invalidation_tests.rs"]
mod invalidation;

struct Fixture {
    state: MagicState,
    pack: crate::CardPack,
    rules: CharacteristicRules,
    games: [FlowAddress; 2],
    objects: [ObjectId; 2],
    effects: [[EffectId; 2]; 2],
}

fn fixture() -> Fixture {
    let pack = crate::CardPack::from_json_lines(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000901","name":"Scope Blessing","layout":"normal","mana_cost":"{W}{W}","type_line":"Enchantment","oracle_text":"White creatures get +1/+1."}"#,
    ).unwrap();
    let card = pack
        .id_for_oracle("00000000-0000-4000-8000-000000000901")
        .unwrap();
    let mut state = crate::MagicEngine::new(
        MatchId([67; 16]),
        [68; 32],
        pack.clone(),
        [(PlayerId(1), vec![card]), (PlayerId(2), vec![card])],
    )
    .unwrap()
    .state;
    let mut rules = CharacteristicRules::default();
    rules
        .register_effect_operation(
            EffectKindId(9),
            CharacteristicEffectOperation::SetColor {
                target_capture: 0,
                color_capture: 1,
            },
        )
        .unwrap();
    let originals = state.objects().iter().map(|(id, _)| id).collect::<Vec<_>>();
    let parent = state.active_flow_address();
    let root_object = enter(&mut state, &pack, &rules, originals[0], parent, PlayerId(1));
    let (begin, child) = child_events(&state);
    apply_committed_batch(&mut state, &begin).unwrap();
    let child_object = enter(&mut state, &pack, &rules, originals[1], child, PlayerId(2));
    let effects = [
        index_effects(&mut state, parent.game, root_object, PlayerId(1)),
        index_effects(&mut state, child.game, child_object, PlayerId(2)),
    ];
    clear_indexes(&mut state);
    Fixture {
        state,
        pack,
        rules,
        games: [parent, child],
        objects: [root_object, child_object],
        effects,
    }
}

fn enter(
    state: &mut MagicState,
    pack: &crate::CardPack,
    rules: &CharacteristicRules,
    object: ObjectId,
    game: FlowAddress,
    controller: PlayerId,
) -> ObjectId {
    let batch = propose_zone_changes(
        state,
        &ZoneChangeContext {
            catalog: pack.catalog(),
            characteristic_rules: rules,
        },
        &[ZoneChangeRequest::move_to(
            object,
            game.game,
            state
                .flow_context(game)
                .unwrap()
                .location(ZoneKind::Battlefield, None)
                .unwrap(),
            RegionPlacement::Top,
            ObjectRole::Permanent(PermanentState {
                base_controller: controller,
                controlled_since: state.next_timestamp,
                tapped: false,
                tap_state_epoch: state.next_timestamp,
                phased_out: false,
                damage: DamageState {
                    marked: GameInt::ZERO,
                    deathtouch_sources: Vec::new(),
                    last_marked_at: None,
                },
                battlefield_timestamp: state.next_timestamp,
                last_declared_attacker_turn: None,
            }),
        )],
    )
    .unwrap();
    let successor = batch.transitions[0].successors[0].object.id;
    let batch = events(state, vec![MagicEventKind::ZoneChanged(batch)]);
    apply_committed_batch(state, &batch).unwrap();
    successor
}

fn index_effects(
    state: &mut MagicState,
    game: GameInstanceId,
    object: ObjectId,
    controller: PlayerId,
) -> [EffectId; 2] {
    let kinds = [
        EffectKind::Continuous(ContinuousEffect {
            affected: AffectedSetPolicy::Locked(vec![ObjectReference::Live(object)]),
            duration_conditions: vec![DurationCondition::ObjectControlledBy {
                object: DurationObject::Source,
                player: DurationPlayer::EffectController,
            }],
            parts: vec![LayerPart {
                layer: ContinuousLayer::Color,
                operation: EffectKindId(9),
                capture_range: 0..2,
                timestamp: state.next_timestamp,
                depends_on: Vec::new(),
                reads: Vec::new(),
                writes: Vec::new(),
            }],
        }),
        EffectKind::Replacement(ReplacementEffect {
            proposal_kind: ProposalKind::LifeChange,
            predicate: None,
            priority: ReplacementClassId(1),
            remaining: Some(1_i64.into()),
        }),
    ];
    kinds.map(|kind| {
        let id = state.effects().next_ids(1).unwrap()[0];
        let value = EffectState {
            id,
            game,
            flow: None,
            source: RulesSource::Object(ObjectReference::Live(object)),
            controller: Some(controller),
            created_at: state.next_timestamp,
            duration: Duration::WhileSource(ObjectReference::Live(object)),
            program: vizier_content_magic::ProgramId::from_index(0),
            kind,
            captured: vec![
                TypedValue::Object(ObjectReference::Live(object)),
                TypedValue::Color(Color::Blue),
            ],
        };
        let batch = events(state, vec![MagicEventKind::EffectCreated(Box::new(value))]);
        apply_committed_batch(state, &batch).unwrap();
        id
    })
}

fn clear_indexes(state: &mut MagicState) {
    state.invalidate_characteristic_effect_index();
    state.invalidate_conditional_duration_effect_index();
    state.invalidate_proposal_effect_index();
    state.invalidate_static_contribution_source_index();
}

fn assert_candidates(f: &Fixture, state: &MagicState, index: usize) {
    let game = f.games[index].game;
    assert_eq!(
        state
            .characteristic_effect_candidates(game, f.objects[index])
            .unwrap(),
        vec![(f.effects[index][0], 0)]
    );
    assert_eq!(
        state.conditional_duration_effect_candidates(game),
        vec![f.effects[index][0]]
    );
    assert_eq!(
        state.proposal_effect_candidates(game, ProposalKind::LifeChange),
        vec![f.effects[index][1]]
    );
    assert_eq!(
        state
            .static_contribution_source_candidates(
                game,
                f.pack.catalog(),
                &f.rules,
                crate::state::StaticContributionSourceScope::All
            )
            .unwrap(),
        vec![f.objects[index]]
    );
}

#[test]
fn queries_warm_only_the_selected_games_indexes_and_restore_without_them() {
    let f = fixture();
    let hash = f.state.canonical_hash();
    assert_candidates(&f, &f.state, 1);
    assert_eq!(
        f.state
            .instances
            .runtime(f.games[0].game)
            .unwrap()
            .indexes
            .populated(),
        [false; 4]
    );
    assert_eq!(
        f.state
            .instances
            .runtime(f.games[1].game)
            .unwrap()
            .indexes
            .populated(),
        [true; 4]
    );
    assert!(
        f.state
            .characteristic_effect_candidates(f.games[1].game, f.objects[0])
            .unwrap()
            .is_empty()
    );
    assert_candidates(&f, &f.state, 0);
    assert!(
        f.state
            .validate_static_contribution_source_index(f.pack.catalog(), &f.rules)
            .unwrap()
    );
    assert_eq!(
        f.state.canonical_hash(),
        hash,
        "warming indexes does not change committed state"
    );
    let record = f.state.serialization_record();
    for game in f.games {
        assert_eq!(
            record
                .instances
                .runtime(game.game)
                .unwrap()
                .indexes
                .populated(),
            [false; 4]
        );
    }
    let restored = MagicState::from_serialization_record(record);
    assert_candidates(&f, &restored, 0);
    assert_candidates(&f, &restored, 1);
    assert_eq!(restored, f.state);
    assert_eq!(restored.canonical_hash(), hash);
    assert_flat_restore(&f.state);
}

#[test]
fn retirement_releases_child_indexes_and_rollback_restores_the_runtime() {
    let mut f = fixture();
    assert_candidates(&f, &f.state, 0);
    assert_candidates(&f, &f.state, 1);
    let [parent, child] = f.games;
    let removal = f.effects[1].map(|effect| MagicEventKind::EffectRemoved {
        effect,
        before: Box::new(f.state.effects().get(effect).unwrap().clone()),
    });
    let batch = events(&f.state, removal.to_vec());
    apply_committed_batch(&mut f.state, &batch).unwrap();
    let returned = propose_zone_changes(
        &f.state,
        &ZoneChangeContext {
            catalog: f.pack.catalog(),
            characteristic_rules: &f.rules,
        },
        &[ZoneChangeRequest::move_to(
            f.objects[1],
            parent.game,
            f.state
                .flow_context(parent)
                .unwrap()
                .location(ZoneKind::Library, Some(PlayerId(2)))
                .unwrap(),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )],
    )
    .unwrap();
    let batch = events(&f.state, vec![MagicEventKind::ZoneChanged(returned)]);
    apply_committed_batch(&mut f.state, &batch).unwrap();
    let complete = events(
        &f.state,
        vec![MagicEventKind::GameInstanceStatusChanged {
            game: child.game,
            before: GameInstanceStatus::Running,
            after: GameInstanceStatus::Complete {
                event: f.state.next_event,
                outcomes: [PlayerId(1), PlayerId(2)]
                    .map(|player| PlayerOutcome {
                        player,
                        result: WinLossDraw::Draw,
                    })
                    .to_vec(),
                reason: EndReason::Rule(RuleTag(729)),
            },
        }],
    );
    apply_committed_batch(&mut f.state, &complete).unwrap();
    assert_candidates(&f, &f.state, 0);
    assert!(
        f.state
            .proposal_effect_candidates(child.game, ProposalKind::LifeChange)
            .is_empty()
    );
    assert!(
        f.state
            .static_contribution_source_candidates(
                child.game,
                f.pack.catalog(),
                &f.rules,
                crate::state::StaticContributionSourceScope::All
            )
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        f.state
            .instances
            .runtime(child.game)
            .unwrap()
            .indexes
            .populated(),
        [true; 4]
    );
    let before = f.state.clone();
    let runtime_allocation = std::ptr::from_ref(f.state.instances.runtime(child.game).unwrap());
    let retired = retirement_events(&f.state);
    let mut invalid = retired.clone();
    let mut failure = events(
        &f.state,
        vec![MagicEventKind::LifeChanged {
            game: parent.game,
            player: PlayerId(1),
            before: 999_i64.into(),
            after: 0_i64.into(),
        }],
    )
    .remove(0);
    failure.sequence = EventSeq(retired.last().unwrap().sequence.0 + 1);
    invalid.push(failure);
    assert!(apply_committed_batch(&mut f.state, &invalid).is_err());
    assert_eq!(f.state, before);
    let restored_runtime = f.state.instances.runtime(child.game).unwrap();
    assert_eq!(std::ptr::from_ref(restored_runtime), runtime_allocation);
    assert_eq!(restored_runtime.indexes.populated(), [true; 4]);
    assert_candidates(&f, &f.state, 0);
    let mut production = f.state.clone();
    assert!(
        crate::state::event::apply_committed_batch_production(&mut production, &invalid).is_err()
    );
    assert_eq!(production, f.state);
    crate::state::event::apply_committed_batch_production(&mut production, &retired).unwrap();
    apply_committed_batch(&mut f.state, &retired).unwrap();
    assert_eq!(production, f.state);
    assert_eq!(production.canonical_hash(), f.state.canonical_hash());
    assert!(f.state.instances.runtime(child.game).is_none());
    assert!(
        f.state
            .conditional_duration_effect_candidates(child.game)
            .is_empty()
    );
    assert!(
        f.state
            .proposal_effect_candidates(child.game, ProposalKind::LifeChange)
            .is_empty()
    );
    assert!(
        f.state
            .static_contribution_source_candidates(
                child.game,
                f.pack.catalog(),
                &f.rules,
                crate::state::StaticContributionSourceScope::All
            )
            .is_err()
    );
    assert_candidates(&f, &f.state, 0);
    assert_flat_restore(&f.state);
}
