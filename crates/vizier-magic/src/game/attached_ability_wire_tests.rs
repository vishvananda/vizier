//! Issued Aura activations and scalar continuations use the public wire domain.
use vizier_core::{ActorId, ClientCommandId, Hash256, MatchId, PlayerId};
use vizier_magic_wire as wire;
use wire::{MagicCommand, MagicEngine, MagicOutcome};

pub(in crate::game) fn attached_abilities_roundtrip_issued_actions_and_roots() {
    for (text, source_is_aura) in [
        (
            "Enchant creature\n{1}: Enchanted creature becomes the creature type of your choice until end of turn.",
            true,
        ),
        (
            "Enchant creature\nEnchanted creature gets +2/+2 and has \"{2}{R}: Target creature can't block this creature this turn.\"",
            false,
        ),
    ] {
        let row = serde_json::json!({
            "oracle_id":"00000000-0000-4000-8000-000000010410", "name":"Generic Wire Aura",
            "layout":"normal", "type_line":"Enchantment — Aura", "mana_cost":"{0}", "oracle_text": text,
        });
        let native = crate::CardPack::from_json_lines(&format!(
            "{}\n{row}",
            crate::game::test_support::CARDS
        ))
        .unwrap();
        let pack = wire::CardPack::from_compiled_catalog(
            native.catalog().clone(),
            native.ruleset().clone(),
            native.canonical_hash(),
        )
        .unwrap();
        let cards = [
            ("Grizzly Bears", PlayerId(1), None),
            ("Grizzly Bears", PlayerId(2), None),
            ("Generic Wire Aura", PlayerId(1), Some(0)),
            ("Mountain", PlayerId(1), None),
            ("Mountain", PlayerId(1), None),
            ("Mountain", PlayerId(1), None),
        ]
        .into_iter()
        .map(|(name, owner, attached_to)| wire::PuzzleCard {
            definition: pack.id_for_name(name).unwrap(),
            owner,
            zone: wire::state::ZoneKind::Battlefield,
            tapped: false,
            plus_one_counters: 0,
            attached_to,
        })
        .collect();
        let mut engine = MagicEngine::new_puzzle(
            MatchId([210; 16]),
            [210; 32],
            pack,
            &wire::PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        boundaries(&engine);
        let object = |name: &str, owner| {
            engine.state().active_objects().find_map(|(id, object)| {
            (matches!(&object.role, wire::state::ObjectRole::Permanent(permanent) if permanent.base_controller == owner) && object.representation.card_like()?.card_definition()? == engine.card_pack().id_for_name(name)?).then_some(id)
        }).unwrap()
        };
        let host = object("Grizzly Bears", PlayerId(1));
        let other = object("Grizzly Bears", PlayerId(2));
        let aura = object("Generic Wire Aura", PlayerId(1));
        let (initial, _) = view(&engine, PlayerId(1));
        let ordinal = initial
            .view()
            .actions
            .iter()
            .find(|action| action.kind == wire::VisibleActionKind::ActivateAbility)
            .and_then(|action| action.ability_ordinal)
            .unwrap();
        let mut outcome = issued(
            &mut engine,
            &MagicCommand::ActivateAbility {
                activation: wire::AbilityActivation {
                    source: if source_is_aura { aura } else { host },
                    ability_ordinal: ordinal,
                },
            },
            1,
        );
        loop {
            boundaries(&engine);
            let next = match outcome {
                MagicOutcome::Suspended(ref pending) => MagicCommand::ChooseTargets {
                    decision_id: pending.id,
                    decision_revision: pending.expected_revision,
                    groups: vec![wire::TargetSelection {
                        group_id: pending.groups[0].id,
                        targets: vec![wire::Target::Object(other)],
                        divisions: vec![],
                    }],
                },
                MagicOutcome::SuspendedPayment(_) => {
                    outcome = pay(&mut engine, 1);
                    continue;
                }
                MagicOutcome::Committed(_) => break,
                ref other => panic!("activation boundary: {other:?}"),
            };
            outcome = issued(&mut engine, &next, 1);
        }
        for id in 2..=3 {
            let holder = engine.project(PlayerId(1)).priority.holder.unwrap();
            let meta = wire::MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(id),
                actor: ActorId(u64::from(holder.0)),
                player: holder,
                base_revision: engine.state().revision(),
                origin: wire::CommandOrigin::Player,
            };
            let outcome = engine.submit(meta, MagicCommand::PassPriority);
            assert!(
                !matches!(
                    outcome,
                    MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_)
                ),
                "{outcome:?}"
            );
            boundaries(&engine);
        }
        if source_is_aura {
            let pending = engine.pending_value_decision().unwrap();
            let elf = engine
                .card_pack()
                .catalog()
                .registries
                .subtypes
                .id_for("Elf")
                .unwrap();
            let choice = MagicCommand::ChooseValue {
                decision_id: pending.id,
                decision_revision: pending.expected_revision,
                value: wire::state::DecisionValue::CreatureType(elf),
            };
            let id = engine.pending_command_id().unwrap().0;
            assert!(matches!(
                issued(&mut engine, &choice, id),
                MagicOutcome::Committed(_)
            ));
        }
        boundaries(&engine);
        assert!(engine.project(PlayerId(1)).stack.is_empty());
        assert_eq!(engine.state().active_effects().count(), 1);
    }
}

fn issued(engine: &mut MagicEngine, command: &MagicCommand, id: u64) -> MagicOutcome {
    let (_, mut projection) = view(engine, PlayerId(1));
    let action = engine
        .player_view_action_for_command(&mut projection, PlayerId(1), command)
        .unwrap_or_else(|error| panic!("issue {command:?}: {error:?}"));
    let (meta, command) = engine
        .player_view_dispatch(&mut projection, &action, ActorId(1), ClientCommandId(id))
        .unwrap();
    engine.submit(meta, command)
}

fn pay(engine: &mut MagicEngine, id: u64) -> MagicOutcome {
    let (view, mut projection) = view(engine, PlayerId(1));
    let request =
        view.recipient()
            .search_request(&wire::RecipientPaymentFactsSource, &[], 1, [210; 32]);
    let plan = wire::plan_recipient_payment(
        engine.card_pack(),
        &request,
        wire::PaymentPlanningLimits {
            outcome_scope: wire::PaymentOutcomeScope::CostBoundary,
            ..Default::default()
        },
    )
    .unwrap()
    .plan
    .expect("recipient payment plan");
    let mut outcome = None;
    for action in plan.decision.steps {
        let (meta, command) = engine
            .player_view_dispatch(&mut projection, &action, ActorId(1), ClientCommandId(id))
            .unwrap();
        let current = engine.submit(meta, command);
        assert!(
            !matches!(
                current,
                MagicOutcome::Rejected(_) | MagicOutcome::Faulted(_)
            ),
            "{current:?}"
        );
        boundaries(engine);
        outcome = Some(current);
    }
    outcome.expect("payment commits")
}

fn boundaries(engine: &MagicEngine) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let (view, _) = view(engine, viewer);
        let graph = view.recipient().graph();
        if graph.pending {
            continue;
        }
        let mut hypothesis = wire::SemanticRootHypothesis {
            rights: engine.recipient_hidden_rights(viewer).unwrap(),
            ..Default::default()
        };
        for player in [PlayerId(1), PlayerId(2)] {
            hypothesis.hands.insert(player, vec![]);
            hypothesis.libraries.insert(player, vec![]);
        }
        let root = MagicEngine::from_semantic_graph(
            MatchId([211; 16]),
            [211; 32],
            engine.card_pack().clone(),
            graph,
            &hypothesis,
        )
        .unwrap();
        // A public root allocates its own handles. Compare the observable
        // characteristics as a multiset, including owner and permanent state.
        let rebound = root.semantic_reference_graph(viewer).unwrap();
        let mut remaining = rebound.battlefield.iter().collect::<Vec<_>>();
        for expected in &graph.battlefield {
            let index = remaining
                .iter()
                .position(|actual| {
                    actual.owner == expected.owner
                        && actual.representation.card_definition()
                            == expected.representation.card_definition()
                        && actual.characteristics == expected.characteristics
                        && actual.counters == expected.counters
                        && actual.permanent == expected.permanent
                })
                .expect("independent root preserves each public permanent");
            remaining.remove(index);
        }
        assert!(remaining.is_empty());
        assert_eq!(rebound.effects.len(), graph.effects.len());
    }
}

fn view(engine: &MagicEngine, viewer: PlayerId) -> (wire::PlayerView, wire::ViewerProjection) {
    let cursor = wire::recipient::ObservationCursor::new(
        wire::recipient::StreamScope {
            session: engine.match_id().0,
            recipient: viewer,
            rules: engine.card_pack().ruleset().hash(),
            content: engine.card_pack().canonical_hash(),
            schema: wire::recipient::CURSOR_SCHEMA,
        },
        wire::recipient::Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    let mut projection = wire::ViewerProjection::for_player_view(viewer, 7);
    let view = engine
        .player_view(&mut projection, cursor, |player, kind| {
            Some(wire::SemanticLocation {
                region: wire::SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap();
    let bytes = wire::encode_player_view(&view).unwrap();
    let restored = wire::decode_player_view(&bytes, engine.card_pack()).unwrap();
    assert_eq!(restored, view);
    (restored, projection)
}
