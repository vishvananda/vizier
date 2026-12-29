use super::*;
use vizier_core::DeterministicRng;

#[path = "subgame_combat_loss_tests.rs"]
mod subgame;

const YDWEN: &str = "15b9b0cc-47ef-4147-aba7-a7adae41921b";

fn cards(additional_block: bool) -> String {
    let ability = "Whenever this creature blocks, flip a coin. If you lose the flip, remove this creature from combat and it can't block this turn. Creatures it was blocking that had become blocked by only this creature this combat become unblocked.";
    let oracle = if additional_block {
        format!("This creature can block an additional creature each combat.\n{ability}")
    } else {
        ability.to_owned()
    };
    let oracle = oracle.replace('\n', "\\n");
    format!(
        "{CARDS}\n{{\"oracle_id\":\"{YDWEN}\",\"name\":\"Ydwen Efreet\",\"layout\":\"normal\",\"mana_cost\":\"{{R}}{{R}}{{R}}\",\"type_line\":\"Creature — Efreet\",\"oracle_text\":\"{oracle}\",\"power\":\"3\",\"toughness\":\"6\"}}"
    )
}

fn match_id_for(win: bool) -> MatchId {
    (0..=u8::MAX)
        .map(|byte| MatchId([byte; 16]))
        .find(|id| {
            DeterministicRng::new(*id, [1; 32], 0)
                .uniform_index(2)
                .unwrap()
                .result
                == u64::from(win)
        })
        .unwrap()
}

fn assert_captured_rule_subjects(engine: &MagicEngine, blocker: ObjectId) {
    use crate::game::rule_query_effect::{QueryEffectRequest, Subject, create};
    use crate::state::{EffectId, RuleQueryKind};
    use vizier_rules::{CapturedRuleKind, DurationKind};
    let before = engine.state.clone();
    let source = ObjectReference::Live(blocker);
    let request = |rule, subject| QueryEffectRequest {
        id: EffectId::from_parts(900, 1),
        source: &source,
        controller: PlayerId(2),
        program: vizier_content_magic::ProgramId::from_index(0),
        subject,
        duration: DurationKind::Permanent,
        rule,
    };
    for (rule, subject, kind, query) in [
        (
            CapturedRuleKind::PlayerLifeTotalLocked,
            Subject::Player(PlayerId(2)),
            RuleQueryKind::Restriction,
            crate::game::rule_query_effect::PLAYER_LIFE_TOTAL_LOCKED,
        ),
        (
            CapturedRuleKind::PlayerProtectionFromEverything,
            Subject::Player(PlayerId(2)),
            RuleQueryKind::Restriction,
            crate::game::rule_query_effect::PLAYER_PROTECTION_FROM_EVERYTHING,
        ),
        (
            CapturedRuleKind::AttackIfAble,
            Subject::Player(PlayerId(2)),
            RuleQueryKind::Requirement,
            crate::game::attack_requirement::ATTACK_IF_ABLE,
        ),
        (
            CapturedRuleKind::AttackIfAble,
            Subject::DirectedAttack(source.clone(), PlayerId(1)),
            RuleQueryKind::Requirement,
            crate::game::attack_requirement::ATTACK_IF_ABLE,
        ),
        (
            CapturedRuleKind::AttackIfAble,
            Subject::Object(source.clone()),
            RuleQueryKind::Requirement,
            crate::game::attack_requirement::ATTACK_IF_ABLE,
        ),
        (
            CapturedRuleKind::CantBlock,
            Subject::Object(source.clone()),
            RuleQueryKind::Restriction,
            crate::game::rule_query_effect::CANT_BLOCK,
        ),
        (
            CapturedRuleKind::CantAttack,
            Subject::Player(PlayerId(2)),
            RuleQueryKind::Restriction,
            crate::game::rule_query_effect::CANT_ATTACK,
        ),
        (
            CapturedRuleKind::CantAttack,
            Subject::Object(source.clone()),
            RuleQueryKind::Restriction,
            crate::game::rule_query_effect::CANT_ATTACK,
        ),
        (
            CapturedRuleKind::CantRegenerateDamagedBySource,
            Subject::Object(source.clone()),
            RuleQueryKind::Restriction,
            crate::game::regeneration_prohibition::CANT_BE_REGENERATED_BY_SOURCE,
        ),
        (
            CapturedRuleKind::CantPreventOrRedirectDamageToObject,
            Subject::Object(source.clone()),
            RuleQueryKind::Restriction,
            crate::game::rule_query_effect::CANT_PREVENT_OR_REDIRECT_DAMAGE_TO_OBJECT,
        ),
        (
            CapturedRuleKind::ExileDamagedBySourceInsteadOfDying,
            Subject::Object(source.clone()),
            RuleQueryKind::Restriction,
            crate::game::rule_query_effect::EXILE_DAMAGED_BY_SOURCE_INSTEAD_OF_DYING,
        ),
        (
            CapturedRuleKind::ControlBlockers,
            Subject::Player(PlayerId(2)),
            RuleQueryKind::Permission,
            crate::game::rule_query_effect::CONTROL_BLOCKERS,
        ),
    ] {
        let expected_subject = match &subject {
            Subject::Player(player) => vec![TypedValue::Player(*player)],
            Subject::Object(object) => vec![TypedValue::Object(object.clone())],
            Subject::DirectedAttack(object, player) => vec![
                TypedValue::Object(object.clone()),
                TypedValue::Player(*player),
            ],
        };
        let MagicEventKind::EffectCreated(effect) =
            create(engine, request(rule, subject)).unwrap().unwrap()
        else {
            panic!("captured rule must create an ordinary query effect");
        };
        assert_eq!(effect.game, engine.state.active_game_id());
        assert_eq!(effect.flow, Some(engine.active_flow_id()));
        assert_eq!(effect.captured, expected_subject);
        assert_eq!(effect.duration, Duration::Permanent);
        let EffectKind::Query(query_effect) = &effect.kind else {
            panic!("captured rule must create a query effect");
        };
        assert_eq!(query_effect.kind, kind);
        assert_eq!(query_effect.query, query);
        assert!(
            crate::game::effect_capture_layout::query_captures_match(
                query_effect,
                &effect.captured
            ),
            "{rule:?} producer must match the recipient graph layout"
        );
    }
    assert!(matches!(
        create(
            engine,
            request(CapturedRuleKind::CantBlock, Subject::Player(PlayerId(2)))
        ),
        Err(crate::game::EngineFault::InvalidResolutionEffect)
    ));
    for rule in [
        CapturedRuleKind::PlayerLifeTotalLocked,
        CapturedRuleKind::PlayerProtectionFromEverything,
    ] {
        assert!(matches!(
            create(engine, request(rule, Subject::Object(source.clone()))),
            Err(crate::game::EngineFault::InvalidResolutionEffect)
        ));
    }
    // A rule about an object that is no longer a permanent does nothing: a
    // creature that left the battlefield is a new object (CR 400.7). Wall of
    // Dust's next-turn restriction on a creature that died since created an
    // effect holding it anyway, and the state refused to commit.
    for rule in [
        CapturedRuleKind::CantBlock,
        CapturedRuleKind::CantAttack,
        CapturedRuleKind::AttackIfAble,
    ] {
        for object in [
            ObjectReference::LastKnown(crate::state::LastKnownId::from_index(999)),
            ObjectReference::Live(ObjectId::from_parts(900, 1)),
            ObjectReference::Live(engine.stack_objects()[0]),
        ] {
            assert!(
                create(engine, request(rule, Subject::Object(object)))
                    .unwrap()
                    .is_none(),
                "{rule:?}"
            );
        }
    }
    assert_eq!(engine.state, before);
}

fn declare_blocks(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    attackers: &[ObjectId],
    blockers: &[ObjectId],
) {
    driver.enter_attack_declaration(engine);
    driver.commit(
        engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: attackers.to_vec(),
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    driver.pass_window(engine);
    driver.commit(
        engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: blockers
                .iter()
                .flat_map(|blocker| {
                    attackers.iter().map(|attacker| BlockAssignment {
                        blocker: *blocker,
                        attacker: *attacker,
                    })
                })
                .collect(),
        },
    );
    assert_eq!(engine.stack_objects().len(), 1, "one blocks trigger");
}

#[test]
fn combat_coin_loss_composes_unblocking_and_duration_without_tapping() {
    for win in [false, true] {
        for count in [1, 2] {
            let (mut engine, initial, mut driver, attackers, blockers) = setup_battlefield(
                match_id_for(win),
                &cards(count == 2),
                &vec![BEARS; count],
                &[YDWEN],
            );
            declare_blocks(&mut engine, &mut driver, &attackers, &blockers);
            if count == 2 && !win {
                assert_membership_selection(&engine, &attackers, blockers[0]);
                assert_captured_rule_subjects(&engine, blockers[0]);
            }
            let restored = MagicEngine::from_serialization_record(
                engine.pack.clone(),
                engine.serialization_record(),
            )
            .unwrap();
            assert_eq!(restored.state, engine.state);
            let before = engine.batches().len();
            driver.pass_window(&mut engine);
            driver.call_heads(&mut engine);
            let combat = engine.active_flow().combat.as_ref().unwrap();
            assert_eq!(combat.blockers.len(), usize::from(win));
            for attacker in &combat.attackers {
                assert_eq!(
                    attacker.block_status == crate::state::BlockStatus::Unblocked,
                    !win
                );
                assert_eq!(attacker.blockers_seen.len(), 1);
            }
            assert_eq!(engine.can_block(blockers[0], PlayerId(2)), win);
            assert!(
                matches!(&engine.state.objects().get(blockers[0]).unwrap().role, ObjectRole::Permanent(permanent) if !permanent.tapped)
            );
            assert_eq!(
                engine.batches()[before..]
                    .iter()
                    .flat_map(|batch| &batch.events)
                    .filter(|event| matches!(event.kind, MagicEventKind::CombatChanged { .. }))
                    .count(),
                // The removal and the unblocking are two instructions.
                if win { 0 } else { 2 }
            );
            if count == 1 {
                driver.finish_turn(&mut engine);
                assert!(
                    engine.can_block(blockers[0], PlayerId(2)),
                    "restriction expires at cleanup"
                );
                assert_eq!(
                    engine.player(PlayerId(2)).unwrap().life.get(),
                    if win { 20 } else { 18 }
                );
            }
            assert_eq!(
                MagicEngine::production_replay(initial, engine.batches()).unwrap(),
                engine.state
            );
        }
    }
}

fn assert_membership_selection(engine: &MagicEngine, attackers: &[ObjectId], blocker: ObjectId) {
    use super::super::{
        combat_effect::{MembershipChange, plan},
        evaluator::ProgramEffect,
    };
    let before = engine.active_flow().combat.as_ref().unwrap().clone();
    let stale = ObjectReference::LastKnown(crate::state::LastKnownId::from_index(999));
    let mut mutations = Vec::new();
    for objects in [Vec::new(), vec![stale.clone()]] {
        assert!(
            plan(
                engine,
                &ProgramEffect::ChangeCombatMembership {
                    kind: MembershipChange::Remove,
                    objects,
                },
                &mut mutations
            )
            .unwrap()
        );
        assert!(
            mutations.is_empty(),
            "empty and last-known selections do not change combat"
        );
    }
    for (kind, objects) in [
        (
            MembershipChange::BecomeUnblocked,
            vec![ObjectReference::Live(attackers[0]), stale.clone()],
        ),
        (
            MembershipChange::Remove,
            vec![
                ObjectReference::Live(blocker),
                ObjectReference::Live(blocker),
                stale,
            ],
        ),
    ] {
        assert!(
            plan(
                engine,
                &ProgramEffect::ChangeCombatMembership { kind, objects },
                &mut mutations
            )
            .unwrap()
        );
    }
    let [
        MagicEventKind::CombatChanged {
            before: Some(staged_before),
            after: Some(after),
            ..
        },
    ] = mutations.as_slice()
    else {
        panic!("membership changes must share the staged combat graph");
    };
    assert_eq!(staged_before.as_ref(), &before);
    assert!(after.blockers.is_empty());
    assert_eq!(
        after.attackers[0].block_status,
        crate::state::BlockStatus::Unblocked
    );
    assert_eq!(
        after.attackers[1].block_status,
        before.attackers[1].block_status
    );
    for (actual, original) in after.attackers.iter().zip(&before.attackers) {
        assert_eq!(actual.blockers_seen, original.blockers_seen);
    }
    assert!(
        plan(
            engine,
            &ProgramEffect::ChangeCombatMembership {
                kind: MembershipChange::Remove,
                objects: attackers
                    .iter()
                    .copied()
                    .map(ObjectReference::Live)
                    .collect(),
            },
            &mut mutations
        )
        .unwrap()
    );
    let [
        MagicEventKind::CombatChanged {
            after: Some(after), ..
        },
    ] = mutations.as_slice()
    else {
        panic!("bulk removal must extend the existing event");
    };
    assert!(after.attackers.is_empty());
    assert!(after.blockers.is_empty());
    assert_eq!(engine.active_flow().combat.as_ref(), Some(&before));
}

#[test]
fn combat_coin_loss_preserves_prior_blockers_and_departed_source_information() {
    for departed_source in [false, true] {
        let second = if departed_source {
            vec![YDWEN]
        } else {
            vec![YDWEN, BEARS]
        };
        let (mut engine, initial, mut driver, attackers, blockers) =
            setup_battlefield(match_id_for(false), &cards(false), &[BEARS], &second);
        declare_blocks(&mut engine, &mut driver, &attackers, &blockers);
        let departed = if departed_source {
            blockers[0]
        } else {
            blockers[1]
        };
        let batch = engine
            .zone_batch(&[ZoneChangeRequest::move_to(
                departed,
                engine.state.root_game,
                engine.location(ZoneKind::Graveyard, Some(PlayerId(2))),
                RegionPlacement::Top,
                ObjectRole::ZoneCard,
            )])
            .unwrap();
        let outcome = engine.commit(
            driver.meta(&engine, PlayerId(2)),
            RulesSource::Rule(RuleTag(998)),
            vec![MagicEventKind::ZoneChanged(batch)],
        );
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        driver.next_command += 1;
        driver.pass_window(&mut engine);
        driver.call_heads(&mut engine);
        let combat = engine.active_flow().combat.as_ref().unwrap();
        assert_eq!(
            combat.attackers[0].block_status == crate::state::BlockStatus::Unblocked,
            departed_source
        );
        assert!(combat.blockers.is_empty());
        assert_eq!(
            MagicEngine::production_replay(initial, engine.batches()).unwrap(),
            engine.state
        );
    }
}

#[test]
fn combat_coin_loss_uses_information_from_before_source_phased_out() {
    crate::game::phasing_keyword::tests::keyword_phasing_carries_foreign_aura_and_precedes_untap_with_replay();
    for (win, phase_back, stopped_first) in [
        (false, false, false),
        (true, false, false),
        (false, true, false),
        (false, false, true),
    ] {
        let (mut engine, initial, mut driver, attackers, blockers) =
            setup_battlefield(match_id_for(win), &cards(false), &[BEARS], &[YDWEN]);
        declare_blocks(&mut engine, &mut driver, &attackers, &blockers);
        if stopped_first {
            let mut mutations = Vec::new();
            assert_eq!(
                Ok(true),
                super::super::combat_effect::plan(
                    &engine,
                    &super::super::evaluator::ProgramEffect::ChangeCombatMembership {
                        kind: super::super::combat_effect::MembershipChange::Remove,
                        objects: vec![ObjectReference::Live(blockers[0])],
                    },
                    &mut mutations,
                )
            );
            commit_mutations(&mut engine, &mut driver, mutations);
        }
        let mutations = super::super::phasing::phase_out_mutations(&engine, &blockers).unwrap();
        commit_mutations(&mut engine, &mut driver, mutations);
        assert!(
            engine
                .active_flow()
                .combat
                .as_ref()
                .unwrap()
                .blockers
                .is_empty()
        );
        if phase_back {
            let mutations =
                super::super::phasing::phase_in_mutations(&engine.state, blockers[0], false)
                    .unwrap();
            commit_mutations(&mut engine, &mut driver, mutations);
        }
        let restored = MagicEngine::from_serialization_record(
            engine.pack.clone(),
            engine.serialization_record(),
        )
        .unwrap();
        assert_eq!(restored.state, engine.state);
        driver.pass_window(&mut engine);
        driver.call_heads(&mut engine);
        assert_eq!(
            engine.active_flow().combat.as_ref().unwrap().attackers[0].block_status
                == crate::state::BlockStatus::Unblocked,
            !win && !phase_back && !stopped_first
        );
        assert!(matches!(
            &engine.state.objects().get(blockers[0]).unwrap().role,
            ObjectRole::Permanent(permanent) if permanent.phased_out != phase_back && !permanent.tapped
        ));
        assert_eq!(
            MagicEngine::production_replay(initial, engine.batches()).unwrap(),
            engine.state
        );
    }
}

fn commit_mutations(engine: &mut MagicEngine, driver: &mut Driver, mutations: Vec<MagicEventKind>) {
    let outcome = engine.commit(
        driver.meta(engine, PlayerId(2)),
        RulesSource::Rule(super::super::phasing::PHASING_RULE),
        mutations,
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    driver.next_command += 1;
}

#[test]
fn information_capture_rejects_malformed_events_and_rolls_back_appends() {
    use crate::state::{CauseRef, CommittedEvent, EventProvenance, VisibilityScope};
    let (mut engine, _, mut driver, attackers, blockers) =
        setup_battlefield(match_id_for(false), &cards(false), &[BEARS], &[YDWEN]);
    declare_blocks(&mut engine, &mut driver, &attackers, &blockers);
    let mutations = super::super::phasing::phase_out_mutations(&engine, &blockers).unwrap();
    let original = engine.state.clone();
    let events = mutations
        .into_iter()
        .enumerate()
        .map(|(index, kind)| CommittedEvent {
            sequence: vizier_core::EventSeq(original.next_event.0 + index as u64),
            provenance: EventProvenance {
                source: RulesSource::Rule(super::super::phasing::PHASING_RULE),
                cause: CauseRef::Rule(super::super::phasing::PHASING_RULE),
                parent: None,
                transaction: original.next_transaction,
            },
            visibility: VisibilityScope::Public,
            kind,
        })
        .collect::<Vec<_>>();
    for production in [false, true] {
        for corruption in 0..7 {
            let mut invalid = events.clone();
            let MagicEventKind::ObjectInformationCaptured(snapshot) = &mut invalid[0].kind else {
                panic!("capture first");
            };
            match corruption {
                0 => snapshot.id = crate::state::LastKnownId::from_index(snapshot.id.index() + 1),
                1 => snapshot.relations.clear(),
                2 => snapshot.effective_owner = PlayerId(1),
                3 => snapshot.observed_at = vizier_core::EventSeq(u64::MAX),
                4 => {
                    let MagicEventKind::ObjectDesignationsChanged { after, .. } =
                        &mut invalid[1].kind
                    else {
                        panic!("link");
                    };
                    after.clear();
                }
                5 => {
                    let MagicEventKind::PermanentChanged { before, .. } = &mut invalid[2].kind
                    else {
                        panic!("phase");
                    };
                    before.tapped = !before.tapped;
                }
                6 => {
                    invalid = vec![events[2].clone()];
                    invalid[0].sequence = original.next_event;
                }
                _ => unreachable!(),
            }
            let mut state = original.clone();
            let result = if production {
                crate::state::apply_committed_batch_production(&mut state, &invalid)
            } else {
                crate::state::apply_committed_batch(&mut state, &invalid)
            };
            assert!(
                result.is_err(),
                "corruption {corruption}, production {production}"
            );
            assert_eq!(
                state, original,
                "rollback {corruption}, production {production}"
            );
        }
    }
    let mut checked = original.clone();
    let mut incremental = crate::state::IncrementalStateHash::from_state(&original);
    let mut production = original;
    crate::state::apply_committed_batch(&mut checked, &events).unwrap();
    crate::state::apply_committed_batch_production(&mut production, &events).unwrap();
    assert_eq!(checked, production);
    incremental.refresh_after_batch(&production, &events);
    assert_eq!(incremental.root(), production.canonical_hash());
    let mut missing = checked;
    missing
        .objects_mut()
        .get_mut(blockers[0])
        .unwrap()
        .designations
        .clear();
    assert_eq!(
        crate::state::object_information::for_reference(
            &missing,
            &ObjectReference::Live(blockers[0])
        ),
        None,
        "do not invent information for initial absence"
    );
}

#[test]
fn combat_coin_loss_does_not_restrict_a_returned_source_incarnation() {
    let (mut engine, initial, mut driver, attackers, blockers) =
        setup_battlefield(match_id_for(false), &cards(false), &[BEARS], &[YDWEN]);
    declare_blocks(&mut engine, &mut driver, &attackers, &blockers);
    let role = engine
        .state
        .objects()
        .get(blockers[0])
        .unwrap()
        .role
        .clone();
    let leaving = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            blockers[0],
            engine.state.root_game,
            engine.location(ZoneKind::Graveyard, Some(PlayerId(2))),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .unwrap();
    let graveyard = leaving.transitions[0].successors[0].object.id;
    commit_mutations(
        &mut engine,
        &mut driver,
        vec![MagicEventKind::ZoneChanged(leaving)],
    );
    let returning = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            graveyard,
            engine.state.root_game,
            engine.location(ZoneKind::Battlefield, None),
            RegionPlacement::Top,
            role,
        )])
        .unwrap();
    let returned = returning.transitions[0].successors[0].object.id;
    commit_mutations(
        &mut engine,
        &mut driver,
        vec![MagicEventKind::ZoneChanged(returning)],
    );
    assert_ne!(returned, blockers[0]);
    driver.pass_window(&mut engine);
    driver.call_heads(&mut engine);
    assert_eq!(
        engine.active_flow().combat.as_ref().unwrap().attackers[0].block_status,
        crate::state::BlockStatus::Unblocked
    );
    assert!(engine.can_block(returned, PlayerId(2)));
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).unwrap(),
        engine.state
    );
}

#[test]
fn combat_coin_loss_uses_current_relations_after_source_control_changes() {
    use crate::state::{
        AffectedSetPolicy, ContinuousEffect, ContinuousLayer, Duration, EffectKind, EffectState,
        LayerPart, TypedValue,
    };
    let (mut engine, initial, mut driver, attackers, blockers) =
        setup_battlefield(match_id_for(false), &cards(false), &[BEARS], &[YDWEN]);
    declare_blocks(&mut engine, &mut driver, &attackers, &blockers);
    let effect = EffectState {
        id: engine.state.effects().next_ids_with_limit(1, 1024).unwrap()[0],
        game: engine.state.root_game,
        flow: Some(engine.active_flow_id()),
        source: RulesSource::Rule(RuleTag(998)),
        controller: Some(PlayerId(1)),
        created_at: engine.state.next_timestamp,
        duration: Duration::Permanent,
        program: vizier_content_magic::ProgramId::from_index(0),
        kind: EffectKind::Continuous(ContinuousEffect {
            affected: AffectedSetPolicy::Locked(vec![ObjectReference::Live(blockers[0])]),
            duration_conditions: Vec::new(),
            parts: vec![LayerPart {
                layer: ContinuousLayer::Control,
                operation: super::super::command::SET_CONTROLLER_EFFECT,
                capture_range: 0..2,
                timestamp: engine.state.next_timestamp,
                depends_on: Vec::new(),
                reads: Vec::new(),
                writes: Vec::new(),
            }],
        }),
        captured: vec![
            TypedValue::Object(ObjectReference::Live(blockers[0])),
            TypedValue::Player(PlayerId(1)),
        ],
    };
    crate::state::profile::begin_transition_counts();
    commit_mutations(
        &mut engine,
        &mut driver,
        vec![MagicEventKind::EffectCreated(Box::new(effect))],
    );
    let counts = crate::state::profile::finish_transition_counts();
    assert_eq!(counts.combat_membership_candidates, 2);
    assert_eq!(counts.combat_membership_removals, 1);
    assert_eq!(engine.controller(blockers[0]), Some(PlayerId(1)));
    assert!(
        engine
            .active_flow()
            .combat
            .as_ref()
            .unwrap()
            .blockers
            .is_empty()
    );
    driver.pass_window(&mut engine);
    driver.call_heads(&mut engine);
    assert_ne!(
        engine.active_flow().combat.as_ref().unwrap().attackers[0].block_status,
        crate::state::BlockStatus::Unblocked
    );
    assert!(!engine.can_block(blockers[0], PlayerId(1)));
    assert_eq!(
        MagicEngine::production_replay(initial, engine.batches()).unwrap(),
        engine.state
    );
}

/// Three restrictions on one object shared a rule tag, so each read as the
/// others: a creature Wall of Dust stopped from attacking could also not be
/// blocked by Walls, and damage dealt to it could not be prevented.
#[test]
fn a_cant_attack_restriction_is_only_that() {
    use crate::game::rule_query_effect::{
        CANT_ATTACK, CANT_BLOCK, QueryEffectRequest, Subject, create, restricts_object,
    };
    use vizier_rules::{CapturedRuleKind, DurationKind};
    let (mut engine, _, driver, creatures, _) =
        setup_battlefield(MatchId(*b"cant-attack-only"), CARDS, &[BEARS], &[BEARS]);
    let bear = creatures[0];
    let source = ObjectReference::Live(bear);
    let event = create(
        &engine,
        QueryEffectRequest {
            id: engine
                .state
                .effects()
                .next_ids_with_limit(1, crate::game::MAXIMUM_LIVE_ARENA_ENTRIES)
                .unwrap()[0],
            source: &source,
            controller: PlayerId(2),
            program: vizier_content_magic::ProgramId::from_index(0),
            subject: Subject::Object(source.clone()),
            duration: DurationKind::Permanent,
            rule: CapturedRuleKind::CantAttack,
        },
    )
    .unwrap()
    .unwrap();
    let outcome = engine.commit(
        driver.meta(&engine, PlayerId(1)),
        RulesSource::Rule(RuleTag(998)),
        vec![event],
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(restricts_object(&engine, CANT_ATTACK, bear));
    assert!(!restricts_object(&engine, CANT_BLOCK, bear));
    assert!(!crate::game::unblockable::cant_be_blocked_by_walls(
        &engine, bear
    ));
    assert!(!restricts_object(
        &engine,
        crate::state::CANT_PREVENT_OR_REDIRECT_DAMAGE_TO_OBJECT,
        bear
    ));
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine
            .semantic_reference_graph(viewer)
            .expect("recipient graph");
        let subject = graph
            .battlefield
            .iter()
            .find(|row| row.owner == PlayerId(1))
            .expect("restricted creature")
            .handle;
        assert_eq!(
            graph.effects[0].captured,
            [TypedValue::Object(crate::SemanticObjectReference::Present(
                subject
            ))]
        );
    }
}

#[test]
fn assignment_restriction_stops_damage_to_an_unpreventable_blocker() {
    use crate::game::rule_query_effect::{QueryEffectRequest, Subject, create};
    use vizier_rules::{CapturedRuleKind, DurationKind};

    let (mut engine, _, mut driver, attackers, blockers) =
        setup_battlefield(MatchId(*b"assign-no-damage"), CARDS, &[BEARS], &[BEARS]);
    let attacker = attackers[0];
    let blocker = blockers[0];
    let ids = engine.state.effects().next_ids_with_limit(2, 1024).unwrap();
    let rules = [
        (CapturedRuleKind::AssignsNoCombatDamage, attacker),
        (
            CapturedRuleKind::CantPreventOrRedirectDamageToObject,
            blocker,
        ),
    ];
    let events = ids
        .into_iter()
        .zip(rules)
        .map(|(id, (rule, subject))| {
            create(
                &engine,
                QueryEffectRequest {
                    id,
                    source: &ObjectReference::Live(attacker),
                    controller: PlayerId(1),
                    program: vizier_content_magic::ProgramId::from_index(0),
                    subject: Subject::Object(ObjectReference::Live(subject)),
                    duration: DurationKind::UntilEndOfTurn,
                    rule,
                },
            )
            .unwrap()
            .unwrap()
        })
        .collect();
    commit_mutations(&mut engine, &mut driver, events);
    assert_eq!(
        engine
            .combat_damage_assignment_amount(attacker)
            .unwrap()
            .get(),
        0
    );
    assert_eq!(
        engine
            .combat_damage_assignment_amount(blocker)
            .unwrap()
            .get(),
        2
    );

    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers,
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    driver.pass_window(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment { blocker, attacker }],
        },
    );
    driver.pass_window(&mut engine);
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    assert!(engine.objects_in(battlefield).contains(&blocker));
    assert!(!engine.objects_in(battlefield).contains(&attacker));
}

#[test]
fn captured_damage_rule_queries_project_for_both_players() {
    use crate::game::rule_query_effect::{QueryEffectRequest, Subject, create};
    use vizier_rules::{CapturedRuleKind, DurationKind};

    for (index, rule) in [
        CapturedRuleKind::CantRegenerateDamagedBySource,
        CapturedRuleKind::CantPreventOrRedirectDamageToObject,
        CapturedRuleKind::ExileDamagedBySourceInsteadOfDying,
    ]
    .into_iter()
    .enumerate()
    {
        let byte = 180 + u8::try_from(index).unwrap();
        let (mut engine, _, driver, creatures, _) =
            setup_battlefield(MatchId([byte; 16]), CARDS, &[BEARS], &[BEARS]);
        let subject = creatures[0];
        let source = ObjectReference::Live(subject);
        let event = create(
            &engine,
            QueryEffectRequest {
                id: engine
                    .state
                    .effects()
                    .next_ids_with_limit(1, crate::game::MAXIMUM_LIVE_ARENA_ENTRIES)
                    .unwrap()[0],
                source: &source,
                controller: PlayerId(1),
                program: vizier_content_magic::ProgramId::from_index(0),
                subject: Subject::Object(source.clone()),
                duration: DurationKind::UntilEndOfTurn,
                rule,
            },
        )
        .unwrap()
        .unwrap();
        assert!(matches!(
            engine.commit(
                driver.meta(&engine, PlayerId(1)),
                RulesSource::Rule(RuleTag(998)),
                vec![event],
            ),
            MagicOutcome::Committed(_)
        ));
        for viewer in [PlayerId(1), PlayerId(2)] {
            let graph = engine
                .semantic_reference_graph(viewer)
                .expect("recipient graph");
            let target = graph
                .battlefield
                .iter()
                .find(|row| row.owner == PlayerId(1))
                .unwrap()
                .handle;
            assert_eq!(
                graph.effects[0].captured,
                [TypedValue::Object(crate::SemanticObjectReference::Present(
                    target
                ))]
            );
        }
    }
}

#[test]
fn source_identity_filter_keeps_the_predecessor_after_zone_changes() {
    use crate::game::evaluator::{PredicateInput, predicate_holds};
    use vizier_rules::ObjectPredicate;

    let (mut engine, _initial, mut driver, _attackers, blockers) =
        setup_battlefield(match_id_for(false), &cards(false), &[BEARS], &[YDWEN]);
    let original = blockers[0];
    let original_ref = ObjectReference::Live(original);
    let role = engine.state.objects().get(original).unwrap().role.clone();
    let filter = ObjectPredicate::Not(Box::new(ObjectPredicate::SameObject(0)));
    assert_eq!(
        predicate_holds(
            &engine.rules_query(),
            &original_ref,
            &filter,
            &[PredicateInput::Object(&original_ref)],
            &[]
        ),
        Ok(false)
    );

    let leaving = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            original,
            engine.state.root_game,
            engine.location(ZoneKind::Graveyard, Some(PlayerId(2))),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .unwrap();
    let graveyard = leaving.transitions[0].successors[0].object.id;
    commit_mutations(
        &mut engine,
        &mut driver,
        vec![MagicEventKind::ZoneChanged(leaving)],
    );
    assert!(engine.state.objects().get(original).is_none());
    let mut identity = original_ref;
    engine
        .rules_query()
        .resume_information_reference(&mut identity)
        .unwrap();
    assert!(matches!(identity, ObjectReference::LastKnown(_)));

    let returning = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            graveyard,
            engine.state.root_game,
            engine.location(ZoneKind::Battlefield, None),
            RegionPlacement::Top,
            role,
        )])
        .unwrap();
    let returned = returning.transitions[0].successors[0].object.id;
    commit_mutations(
        &mut engine,
        &mut driver,
        vec![MagicEventKind::ZoneChanged(returning)],
    );
    let query = engine.rules_query();
    assert_eq!(
        predicate_holds(
            &query,
            &identity,
            &filter,
            &[PredicateInput::Object(&identity)],
            &[]
        ),
        Ok(false)
    );
    assert_eq!(
        predicate_holds(
            &query,
            &ObjectReference::Live(returned),
            &filter,
            &[PredicateInput::Object(&identity)],
            &[]
        ),
        Ok(true)
    );
    assert_eq!(
        predicate_holds(
            &query,
            &ObjectReference::Live(returned),
            &filter,
            &[PredicateInput::Object(&ObjectReference::Live(returned))],
            &[]
        ),
        Ok(false)
    );
}
