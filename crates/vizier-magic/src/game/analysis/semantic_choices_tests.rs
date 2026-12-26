use super::*;
use crate::state::ZoneKind;
use crate::{AnalysisHandle, CardPack, CommandOrigin, MagicCommandMeta, MagicEngine, MagicOutcome};
use std::collections::BTreeMap;
use vizier_core::{ActorId, ClientCommandId, MatchId};

fn fireball(seed: u8, recast: bool) -> HypotheticalPosition {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/generic-decisions.jsonl"
    )))
    .unwrap();
    let mountain = pack
        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
        .unwrap();
    let fireball = pack
        .id_for_oracle("aa7714b0-2bfb-458a-8ebf-37ec2c53383e")
        .unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([seed; 16]),
        [seed; 32],
        pack,
        [
            (PlayerId(1), vec![mountain, fireball]),
            (PlayerId(2), vec![mountain; 2]),
        ],
        2,
    )
    .unwrap();
    // Perturb only the independently owned protocol fence. Equal semantic
    // answers must bind to the actual local request, never retain this number.
    engine.state.revision = vizier_core::StateRevision(u64::from(seed));
    engine.state.next_transaction = crate::state::TransactionId(u64::from(seed));
    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))));
    let land = *hand
        .iter()
        .find(|object| engine.card_definition(**object) == Some(mountain))
        .unwrap();
    let spell = *hand
        .iter()
        .find(|object| engine.card_definition(**object) == Some(fireball))
        .unwrap();
    let mut meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(1),
        actor: ActorId(1),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: CommandOrigin::Player,
    };
    assert!(matches!(
        engine.submit(meta, MagicCommand::PlayLand { object: land }),
        MagicOutcome::Committed(_)
    ));
    let land = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    meta.command_id = ClientCommandId(2);
    meta.base_revision = engine.state.revision;
    let outcome = engine.submit(meta, MagicCommand::CastSpell { object: spell });
    let MagicOutcome::SuspendedVariables(request) = outcome else {
        panic!("{outcome:?}")
    };
    if recast {
        assert!(matches!(
            engine.submit(
                meta,
                MagicCommand::DecisionCancellation {
                    decision_id: request.id,
                    decision_revision: request.expected_revision
                }
            ),
            MagicOutcome::DecisionAborted
        ));
        meta.command_id = ClientCommandId(3);
        meta.base_revision = engine.state.revision;
        assert!(matches!(
            engine.submit(meta, MagicCommand::CastSpell { object: spell }),
            MagicOutcome::SuspendedVariables(_)
        ));
    }
    HypotheticalPosition::new(
        engine,
        u64::from(seed),
        BTreeMap::from([(AnalysisHandle(3), land), (AnalysisHandle(99), spell)]),
    )
}

/// Pays the payment `position` asks for whole, with the shortest prefix of
/// its offered sources that pays it.
fn pay_whole(position: &HypotheticalPosition) -> HypotheticalPosition {
    let sources = position
        .legal_actions(1024)
        .unwrap()
        .actions
        .into_iter()
        .filter_map(|action| match action.kind {
            crate::SimulationActionKind::PaySource {
                source,
                ordinal,
                mana,
                counters_removed,
                sacrifice,
                ..
            } => Some(crate::SimulationManaActivation {
                source,
                ordinal,
                mana,
                counters_removed,
                sacrifice,
            }),
            _ => None,
        })
        .collect::<Vec<_>>();
    for count in 0..=sources.len() {
        let answer = SemanticDecisionAnswer {
            player: position.actor(),
            kind: SemanticDecisionKind::Payment(SemanticPaymentAnswer::Pay(
                crate::SimulationPaymentSelection {
                    sources: sources[..count].to_vec(),
                    ..crate::SimulationPaymentSelection::default()
                },
            )),
        };
        if let Ok(SimulationTransition::Complete { position, .. }) =
            position.fork_after_answer(&answer, 4096)
        {
            return position;
        }
    }
    panic!("no prefix of the offered sources pays")
}

fn next(position: &HypotheticalPosition, answer: &SemanticDecisionAnswer) -> HypotheticalPosition {
    match position.fork_after_answer(answer, 4096).unwrap() {
        SimulationTransition::Complete { position, .. } => position,
        SimulationTransition::WorkLimit { .. } | SimulationTransition::Illegal { .. } => {
            panic!("fixture exceeds budget")
        }
    }
}

#[test]
fn semantic_answers_rebind_real_numeric_and_target_requests_across_fences() {
    let worlds = [fireball(31, false), fireball(32, true)];
    let requests: Vec<_> = worlds
        .iter()
        .map(|world| world.observe(PlayerId(1)).variable.unwrap())
        .collect();
    assert_ne!(requests[0].id, requests[1].id);
    assert_ne!(requests[0].revision, requests[1].revision);
    let answers = worlds[0].pending_answers(1024).unwrap();
    assert_eq!(answers, worlds[1].pending_answers(1024).unwrap());
    assert!(answers.complete);
    for world in &worlds {
        let before = world.engine.serialization_record();
        for answer in &answers.choices {
            let child = next(world, answer);
            if matches!(answer.kind, SemanticDecisionKind::CancelVariables) {
                assert!(child.observe(PlayerId(1)).variable.is_none());
                assert!(child.observe(PlayerId(1)).decision.is_none());
            } else {
                let targets = child.pending_answers(1024).unwrap();
                assert!(targets.complete);
                for target in &targets.choices {
                    let grandchild = next(&child, target);
                    let view = grandchild.observe(PlayerId(1));
                    assert!(view.decision.is_none());
                    assert!(
                        view.payment.is_some()
                            || matches!(target.kind, SemanticDecisionKind::CancelTargets)
                    );
                }
            }
        }
        assert_eq!(world.engine.serialization_record(), before);
    }
}

#[test]
fn semantic_prefixes_preserve_bindings_without_ui_order_or_occurrence_fences() {
    let world = fireball(34, false);
    let mut context =
        Context::from_engine(&world.engine, &world.root_bindings, PlayerId(1)).unwrap();
    let variable = context.view.variable.take().unwrap();
    let land = context.view.battlefield[0].handle;
    let spell = context
        .view
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(PlayerId(1)))
        .unwrap()
        .cards[0]
        .handle;
    context.view.decision = Some(crate::VisibleTargetDecision {
        id: variable.id,
        revision: variable.revision,
        subject: PlayerId(1),
        authority: PlayerId(1),
        cancelable: false,
        prompt: String::new(),
        options: Vec::new(),
        groups: vec![crate::TargetGroupRequest {
            id: 7,
            occurrence_id: 123,
            minimum: 1,
            maximum: 2,
            ordered: false,
            allow_repeated: false,
            candidate_partitions: Vec::new(),
            relations: Vec::new(),
            candidates: vec![VisibleTarget::Handle(spell), VisibleTarget::Handle(land)],
            prompt: String::new(),
            division_total: None,
            division_at_most: false,
        }],
    });
    let first = answers(&context, 2).unwrap();
    assert!(!first.complete);
    let group = &mut context.view.decision.as_mut().unwrap().groups[0];
    group.candidates.reverse();
    group.occurrence_id = 999;
    assert_eq!(first, answers(&context, 2).unwrap());
    let SemanticDecisionKind::Targets(groups) = &first.choices[0].kind else {
        panic!("targets")
    };
    assert_eq!(
        groups[0].targets,
        vec![SimulationTarget::Card(AnalysisHandle(3))]
    );
    let MagicCommand::ChooseTargets { groups, .. } = command(&context, &first.choices[0]).unwrap()
    else {
        panic!("command")
    };
    assert_eq!(
        groups[0].targets,
        vec![crate::Target::Object(
            world.root_bindings[&AnalysisHandle(3)]
        )]
    );
}

#[test]
fn semantic_choices_reject_forged_answers_and_preserve_budget_and_parent() {
    let world = fireball(35, false);
    assert_eq!(
        world.pending_answers(1025),
        Err(SimulationError::WorkBudget)
    );
    let zero = world.pending_answers(0).unwrap();
    assert!(zero.choices.is_empty() && !zero.complete);
    let one = world.pending_answers(1).unwrap();
    assert_eq!(one.choices[0].kind, SemanticDecisionKind::CancelVariables);
    assert!(!one.complete);
    let before = world.engine.serialization_record();
    for answer in [
        SemanticDecisionAnswer {
            player: PlayerId(2),
            kind: SemanticDecisionKind::CancelVariables,
        },
        SemanticDecisionAnswer {
            player: PlayerId(1),
            kind: SemanticDecisionKind::CancelTargets,
        },
        SemanticDecisionAnswer {
            player: PlayerId(1),
            kind: SemanticDecisionKind::Variables(vec![(VariableId(999), 0.into())]),
        },
        SemanticDecisionAnswer {
            player: PlayerId(1),
            kind: SemanticDecisionKind::Variables(vec![(VariableId(0), i64::MAX.into())]),
        },
    ] {
        assert!(matches!(
            world.fork_after_answer(&answer, 4096),
            Err(SimulationError::InvalidAction)
        ));
    }
    assert!(matches!(
        world.fork_after_answer(&one.choices[0], 0),
        Ok(SimulationTransition::WorkLimit { work_used: 0 })
    ));
    assert_eq!(world.engine.serialization_record(), before);
}

#[test]
fn semantic_payment_answers_use_existing_manual_payment_and_commit() {
    let root = fireball(36, false);
    let numeric = root
        .pending_answers(1024)
        .unwrap()
        .choices
        .into_iter()
        .find(|answer| matches!(answer.kind, SemanticDecisionKind::Variables(_)))
        .unwrap();
    let target = next(&root, &numeric);
    let empty=target.pending_answers(1024).unwrap().choices.into_iter().find(|answer| matches!(&answer.kind,SemanticDecisionKind::Targets(groups) if groups.iter().all(|group|group.targets.is_empty()))).unwrap();
    let payment = next(&target, &empty);
    let answers = payment.pending_answers(1024).unwrap();
    assert!(answers.complete);
    let committed = pay_whole(&payment);
    let view = committed.observe(PlayerId(1));
    assert!(view.payment.is_none());
    assert_eq!(view.stack.len(), 1);
    let cancel = answers
        .choices
        .iter()
        .find(|answer| {
            matches!(
                answer.kind,
                SemanticDecisionKind::Payment(SemanticPaymentAnswer::Cancel)
            )
        })
        .unwrap();
    assert!(next(&payment, cancel).observe(PlayerId(1)).stack.is_empty());
}

#[test]
fn semantic_mode_answers_resolve_all_production_entry_colors() {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/generic-decisions.jsonl"
    )))
    .unwrap();
    let card = pack
        .id_for_oracle("00000000-0000-4000-8000-000000000963")
        .unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([37; 16]),
        [37; 32],
        pack,
        [(PlayerId(1), vec![card; 2]), (PlayerId(2), vec![card; 2])],
        1,
    )
    .unwrap();
    let source = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let submit = |engine: &mut MagicEngine, player: PlayerId, id: u64, command: MagicCommand| {
        let meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(id),
            actor: ActorId(u64::from(player.0)),
            player,
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        };
        engine.submit(meta, command)
    };
    assert!(matches!(
        submit(
            &mut engine,
            PlayerId(1),
            1,
            MagicCommand::CastSpell { object: source }
        ),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        submit(&mut engine, PlayerId(1), 2, MagicCommand::PassPriority),
        MagicOutcome::Committed(_)
    ));
    assert!(matches!(
        submit(&mut engine, PlayerId(2), 3, MagicCommand::PassPriority),
        MagicOutcome::SuspendedModes(_)
    ));
    let world = HypotheticalPosition::new(engine, 37, BTreeMap::new());
    let answers = world.pending_answers(5).unwrap();
    assert!(answers.complete && answers.choices.len() == 5);
    let before = world.engine.serialization_record();
    let mut colors = std::collections::BTreeSet::new();
    for answer in &answers.choices {
        assert!(matches!(answer.kind, SemanticDecisionKind::Modes(_)));
        let child = next(&world, answer);
        let source = child
            .engine
            .objects_in(child.engine.location(ZoneKind::Battlefield, None))[0];
        let object = child.engine.state.objects().get(source).unwrap();
        let marker = object
            .designations
            .iter()
            .find(|marker| marker.kind == crate::state::CHOSEN_COLOR_DESIGNATION)
            .unwrap();
        let crate::state::TypedValue::Color(color) = marker.value else {
            panic!("color")
        };
        colors.insert(color);
    }
    assert_eq!(colors.len(), 5);
    assert_eq!(world.engine.serialization_record(), before);
}

#[test]
fn semantic_position_uses_production_numeric_and_target_continuations() {
    let worlds = [fireball(41, false), fireball(42, true)]
        .map(|world| world.into_semantic_position().unwrap());
    let answers = worlds[0].pending_answers(1024).unwrap();
    assert_eq!(answers, worlds[1].pending_answers(1024).unwrap());
    for world in &worlds {
        for answer in &answers.choices {
            let crate::SemanticTransition::Complete {
                position: child, ..
            } = world.fork_after_answer(answer, 4096).unwrap()
            else {
                panic!("work limit")
            };
            if matches!(answer.kind, SemanticDecisionKind::Variables(_)) {
                let targets = child.pending_answers(1024).unwrap();
                assert!(targets.complete);
                for target in &targets.choices {
                    let crate::SemanticTransition::Complete {
                        position: grandchild,
                        ..
                    } = child.fork_after_answer(target, 4096).unwrap()
                    else {
                        panic!("work limit")
                    };
                    assert!(grandchild.observe(PlayerId(1)).unwrap().decision.is_none());
                    if !matches!(target.kind, SemanticDecisionKind::CancelTargets) {
                        assert!(grandchild.observe(PlayerId(1)).unwrap().payment.is_some());
                    }
                }
            }
        }
        assert!(world.observe(PlayerId(1)).unwrap().variable.is_some());
    }
}

#[test]
fn announcement_choices_roundtrip_paid_fireball_without_repaying() {
    use crate::state::{ObjectRole, TargetRef, ZoneKind};
    use crate::{SemanticReferenceTarget, SimulationAction, SimulationActionKind};
    let mut world = fireball(38, false);
    let choice = world
        .pending_answers(1024)
        .unwrap()
        .choices
        .into_iter()
        .find(|answer| matches!(answer.kind, SemanticDecisionKind::Variables(_)))
        .unwrap();
    world = next(&world, &choice);
    let group = world.observe(PlayerId(1)).decision.unwrap().groups[0].id;
    world = next(
        &world,
        &SemanticDecisionAnswer {
            player: PlayerId(1),
            kind: SemanticDecisionKind::Targets(vec![SemanticTargetGroup {
                group_id: group,
                targets: vec![SimulationTarget::Player(PlayerId(2))],
                divisions: vec![],
            }]),
        },
    );
    for _ in 0..3 {
        if world.observe(PlayerId(1)).payment.is_none() {
            break;
        }
        world = pay_whole(&world);
    }
    assert!(world.observe(PlayerId(1)).payment.is_none());
    // Perturb this independent engine's local occurrence without changing the
    // target specification or selected target. Fireball has no division payload.
    let object = world
        .engine
        .objects_in(world.engine.location(ZoneKind::Stack, None))[0];
    let ObjectRole::Spell(spell) = &mut world
        .engine
        .state
        .objects_mut()
        .get_mut(object)
        .unwrap()
        .role
    else {
        panic!("spell")
    };
    assert!(spell.choices.divisions.is_empty());
    spell.choices.target_groups[0].occurrence = crate::state::TargetOccurrenceId(999);
    let graph = world.engine.semantic_reference_graph(PlayerId(1)).unwrap();
    let references = &graph.stack[0].references;
    let facts = references.choices.as_ref().unwrap();
    assert_eq!(facts.variables.len(), 1);
    assert_eq!(facts.variables[0].1.get(), 0);
    let choices = facts
        .reconstruct(
            references,
            |target| match *target {
                SemanticReferenceTarget::Player(player) => Ok(TargetRef::Player(player)),
                _ => Err(SimulationError::IncompleteKnowledge),
            },
            |_| Err(SimulationError::IncompleteKnowledge),
        )
        .unwrap();
    let object = world
        .engine
        .objects_in(world.engine.location(ZoneKind::Stack, None))[0];
    let ObjectRole::Spell(spell) = &mut world
        .engine
        .state
        .objects_mut()
        .get_mut(object)
        .unwrap()
        .role
    else {
        panic!("spell")
    };
    let cost = spell.cost.clone();
    let paid = spell.payment.clone();
    assert_ne!(
        spell.choices.target_groups[0].occurrence,
        choices.target_groups[0].occurrence
    );
    spell.choices = choices;
    assert_eq!(spell.cost, cost);
    assert_eq!(spell.payment, paid);
    vizier_core::ValidateDomain::validate(&world.engine.state).unwrap();
    let mut restored = HypotheticalPosition::new(*world.engine, 90, BTreeMap::new());
    for _ in 0..2 {
        let SimulationTransition::Complete { position, .. } = restored
            .fork_after(
                &SimulationAction {
                    player: restored.actor(),
                    kind: SimulationActionKind::Pass,
                },
                4096,
            )
            .unwrap()
        else {
            panic!("budget")
        };
        restored = position;
    }
    let view = restored.observe(PlayerId(1));
    assert!(view.stack.is_empty());
    assert!(view.battlefield[0].tapped);
    assert_eq!(restored.engine.player(PlayerId(1)).unwrap().life.get(), 20);
    assert_eq!(restored.engine.player(PlayerId(2)).unwrap().life.get(), 20);
    assert!(restored.engine.player(PlayerId(1)).unwrap().mana.is_empty());
}
