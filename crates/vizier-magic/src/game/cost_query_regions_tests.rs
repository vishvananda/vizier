use super::*;
use crate::game::evaluator::{EvaluationError, RuntimeQueries, RuntimeValue, evaluate};
use crate::state::{ObjectRole, TargetRef};
use crate::{CardPack, PuzzleCard, PuzzleSetup};
use vizier_content_magic::PermanentType;
use vizier_core::{MatchId, PlayerId};
use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProgramKind, ProposalKind, QueryKind, RegionKind,
    Register, SelectorKind, ValueType,
};

const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000997","name":"Count Device","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"{T}: Add {G}."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000998","name":"Known Bear","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"","power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000999","name":"Count Watcher","layout":"normal","mana_cost":"{U}{U}","type_line":"Enchantment","oracle_text":"Whenever a Forest an opponent controls becomes tapped, you gain 1 life."}"#,
);

fn engine() -> MagicEngine {
    engine_with_condition(None)
}

fn engine_with_condition(condition: Option<i64>) -> MagicEngine {
    engine_with_trigger(condition, false)
}

fn engine_with_trigger(condition: Option<i64>, library_target: bool) -> MagicEngine {
    engine_with_private_hand_and_trigger(&[], condition, library_target, false)
}

fn engine_with_private_hand(hand: &[&str]) -> MagicEngine {
    engine_with_private_hand_and_trigger(hand, None, false, false)
}

fn engine_with_private_hand_and_trigger(
    hand: &[&str],
    condition: Option<i64>,
    library_target: bool,
    select_hand: bool,
) -> MagicEngine {
    let original = CardPack::from_json_lines(CARDS).unwrap();
    let mut catalog = original.catalog().clone();
    let program = catalog
        .programs
        .iter_mut()
        .find(|program| {
            program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::AddResource,
                        ..
                    }
                )
            })
        })
        .unwrap();
    let opponent = Register::new(3, ValueType::Player);
    let amount = Register::new(2, ValueType::Int);
    let operation = program
        .operations
        .iter_mut()
        .find(|operation| {
            matches!(operation,
        Operation::ConstInt { out, value: 1 } if *out == amount)
        })
        .unwrap();
    *operation = Operation::Query {
        out: amount,
        kind: QueryKind::PlayerHandSize,
        inputs: vec![opponent],
    };
    program.operations.insert(
        0,
        Operation::Query {
            out: opponent,
            kind: QueryKind::OpponentOfPlayer,
            inputs: vec![program.parameters[0]],
        },
    );
    program.required_capabilities.insert(Capability::StateQuery);
    if select_hand {
        let region = Register::new(4, ValueType::Region);
        let members = Register::new(5, ValueType::ObjectSet);
        let amount_query = program
            .operations
            .iter()
            .position(
                |operation| matches!(operation, Operation::Query { out, .. } if *out == amount),
            )
            .unwrap();
        program.operations.splice(
            amount_query..=amount_query,
            [
                Operation::ResolveRegion {
                    out: region,
                    kind: RegionKind::Hand,
                    owner: Some(opponent),
                },
                Operation::Select {
                    out: members,
                    selector: SelectorKind::ObjectsInRegion,
                    maximum: 64,
                    inputs: vec![region],
                },
                Operation::Query {
                    out: amount,
                    kind: QueryKind::ObjectSetSize,
                    inputs: vec![members],
                },
            ],
        );
        program
            .required_capabilities
            .insert(Capability::CandidateSelection);
        program
            .required_capabilities
            .insert(Capability::RegionQuery);
    }
    original
        .ruleset()
        .verify(program)
        .expect("production count query");
    if let Some(threshold) = condition {
        transactions::add_hand_trigger(&mut catalog, original.ruleset(), threshold);
    }
    if library_target {
        catalog
            .abilities
            .iter_mut()
            .find(|ability| ability.trigger.is_some())
            .unwrap()
            .targets = vec![vizier_content_magic::TargetGroupDefinition {
            maximum_source_counter: None,
            minimum: 1,
            maximum: 1,
            predicate: vizier_content_magic::TargetPredicate::SourceControllerZoneCards {
                zone: vizier_content_magic::AbilityZone::Library,
                card_types: Vec::new(),
            },
            distinct: true,
            chooser: vizier_content_magic::TargetChooser::AbilityController,
        }];
    }
    let hash = catalog.canonical_hash();
    let pack = CardPack::from_compiled_catalog(catalog, original.ruleset().clone(), hash).unwrap();
    let cards = [
        ("Count Device", PlayerId(1), ZoneKind::Battlefield),
        ("Known Bear", PlayerId(2), ZoneKind::Battlefield),
        ("Known Bear", PlayerId(1), ZoneKind::Library),
        ("Count Watcher", PlayerId(1), ZoneKind::Battlefield),
    ]
    .into_iter()
    .chain(hand.iter().map(|name| (*name, PlayerId(2), ZoneKind::Hand)))
    .map(|(name, owner, zone)| PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect();
    MagicEngine::new_puzzle(
        MatchId([99; 16]),
        [99; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

#[path = "cost_query_transaction_tests.rs"]
mod transactions;

#[test]
fn unlinked_retained_source_is_unavailable_not_proven_absent() {
    let mut engine = engine();
    let object = engine.objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))[0];
    let batch = engine
        .zone_batch(&[crate::state::ZoneChangeRequest::retire(object)])
        .unwrap();
    let known = batch.transitions[0].last_known.id;
    let mut setup = crate::game::semantic_setup::SemanticSetup::new(engine).unwrap();
    setup
        .stage(vec![crate::state::MagicEventKind::ZoneChanged(batch)])
        .unwrap();
    engine = setup.finish_at_observed_boundary().unwrap();
    let reference = ObjectReference::LastKnown(known);
    assert_eq!(
        RuntimeQueries::current_object(&engine.rules_query(), &reference),
        super::super::evaluator::RuntimeLookup::Absent
    );
    let before = engine.serialization_record();
    engine
        .install_cost_unlinked_sources(BTreeSet::from([object]))
        .unwrap();
    for engine in [&engine, &engine.clone()] {
        assert_eq!(
            RuntimeQueries::current_object(&engine.rules_query(), &reference),
            super::super::evaluator::RuntimeLookup::Unavailable
        );
        assert!(engine.rules_query().reference_object(&reference).is_some());
        let query = engine.query_environment().query(&engine.state);
        assert_eq!(
            RuntimeQueries::current_object(&query, &reference),
            super::super::evaluator::RuntimeLookup::Unavailable
        );
        assert_eq!(engine.serialization_record(), before);
    }
    let live = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    assert_eq!(
        engine.install_cost_unlinked_sources(BTreeSet::from([live])),
        Err(SimulationError::InvalidObservation)
    );
    assert_eq!(
        RuntimeQueries::current_object(&engine.rules_query(), &reference),
        super::super::evaluator::RuntimeLookup::Unavailable,
        "failed replacement keeps the admitted domain"
    );
    engine.install_cost_query_regions(BTreeMap::new()).unwrap();
    assert_eq!(
        RuntimeQueries::current_object(&engine.rules_query(), &reference),
        super::super::evaluator::RuntimeLookup::Unavailable,
        "region replacement cannot grant a missing physical link"
    );
}

fn hand(engine: &MagicEngine) -> ObjectLocation {
    engine.location(ZoneKind::Hand, Some(PlayerId(2)))
}

fn unknown_hand(engine: &mut MagicEngine, count: u32) {
    engine
        .install_cost_query_regions(BTreeMap::from([(
            hand(engine),
            RegionObjectKnowledge::partial(count, Vec::new(), BTreeMap::new()).unwrap(),
        )]))
        .unwrap();
}

struct CostFactsOnly;

impl crate::RecipientHypothesisSource for CostFactsOnly {
    fn sample_root(
        &self,
        _: &CardPack,
        _: &crate::SemanticReferenceGraph,
        _: &crate::recipient::knowledge_batch::RecipientKnowledge,
        _: &BTreeMap<PlayerId, crate::SemanticHiddenRights>,
        _: [u8; 32],
    ) -> Result<crate::SemanticRootHypothesis, SimulationError> {
        Err(SimulationError::UnsupportedProfile)
    }

    fn payment_root(
        &self,
        pack: &CardPack,
        graph: &crate::SemanticReferenceGraph,
        knowledge: &crate::recipient::knowledge_batch::RecipientKnowledge,
        rights: &BTreeMap<PlayerId, crate::SemanticHiddenRights>,
        _: [u8; 32],
    ) -> Result<crate::RecipientPaymentRoot, SimulationError> {
        crate::RecipientPaymentFacts::from_view(pack, graph, knowledge, rights)
            .map(crate::RecipientPaymentRoot::Facts)
    }
}

fn recipient_view(engine: &MagicEngine) -> crate::PlayerView {
    use crate::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
    let pack = engine.card_pack();
    let cursor = ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: PlayerId(1),
            rules: pack.ruleset().hash(),
            content: pack.canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: vizier_core::Hash256::ZERO,
        },
    )
    .unwrap();
    engine
        .player_view(
            &mut crate::ViewerProjection::for_player_view(PlayerId(1), 9),
            cursor,
            |player, kind| {
                Some(crate::SemanticLocation {
                    region: crate::SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                    container: None,
                })
            },
        )
        .unwrap()
}

#[test]
fn private_hand_composition_does_not_change_exact_visible_count_mana() {
    let source = CostFactsOnly;
    let mut views = Vec::new();
    let mut previews = Vec::new();
    for hidden in ["Known Bear", "Count Watcher"] {
        let engine = engine_with_private_hand(&[hidden]);
        let before = engine.serialization_record();
        let view = recipient_view(&engine);
        let offer = view
            .view()
            .actions
            .iter()
            .find(|offer| offer.kind == crate::VisibleActionKind::ActivateManaAbility)
            .expect("count-mana source");
        let prepared = crate::prepare_recipient_interactions(
            engine.card_pack(),
            &view.recipient().search_request(&source, &[], 1, [99; 32]),
            view.view(),
            crate::PaymentPlanningLimits {
                outcome_scope: crate::PaymentOutcomeScope::CostBoundary,
                ..Default::default()
            },
        )
        .expect("facts-only preparation");
        let preview = prepared
            .mana
            .iter()
            .find(|entry| entry.offer_id == offer.id)
            .expect("standalone count preview")
            .after
            .as_ref()
            .expect("exact visible count");
        previews.push((offer.id, preview.players[0].mana.green));
        views.push(view);
        assert_eq!(engine.serialization_record(), before);
    }
    assert_eq!(views[0], views[1], "hidden faces stay out of the view");
    assert_eq!(previews[0], previews[1]);
    assert_eq!(previews[0].1, 1);
}

#[test]
fn hidden_hand_selection_keeps_the_issued_mana_action_without_an_exact_quote() {
    use crate::{CommandOrigin, MagicCommand, MagicCommandMeta, MagicOutcome};
    use vizier_core::{ActorId, ClientCommandId};

    let source = CostFactsOnly;
    let mut views = Vec::new();
    for hidden in ["Known Bear", "Count Watcher"] {
        let mut engine = engine_with_private_hand_and_trigger(&[hidden], None, false, true);
        let view = recipient_view(&engine);
        assert!(view.recipient().graph().visible_other_hands.is_empty());
        let offer = view
            .view()
            .actions
            .iter()
            .find(|offer| offer.kind == crate::VisibleActionKind::ActivateManaAbility)
            .expect("issued mana action");
        let before = engine.serialization_record();
        let prepared = crate::prepare_recipient_interactions(
            engine.card_pack(),
            &view.recipient().search_request(&source, &[], 1, [99; 32]),
            view.view(),
            crate::PaymentPlanningLimits {
                outcome_scope: crate::PaymentOutcomeScope::CostBoundary,
                ..Default::default()
            },
        )
        .expect("per-offer result");
        let preview = prepared
            .mana
            .iter()
            .find(|entry| entry.offer_id == offer.id)
            .expect("same issued offer");
        assert_eq!(
            preview.after.as_ref().err().copied(),
            Some(SimulationError::QueryUnavailable),
        );
        assert_eq!(engine.serialization_record(), before);
        let activation = engine.available_mana_abilities(PlayerId(1))[0];
        let outcome = engine.submit(
            MagicCommandMeta {
                match_id: engine.match_id(),
                command_id: ClientCommandId(80),
                actor: ActorId(1),
                player: PlayerId(1),
                base_revision: engine.state.revision,
                origin: CommandOrigin::Player,
            },
            MagicCommand::ActivateManaAbility { activation },
        );
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        assert_eq!(engine.project(PlayerId(1)).players[0].mana.green, 1);
        views.push(view);
    }
    assert_eq!(views[0], views[1]);
}

#[test]
fn native_mana_queries_read_unknown_hand_counts_and_invalidate_the_old_memo() {
    let mut engine = engine();
    let source = engine.available_mana_abilities(PlayerId(1))[0];
    let original = engine.serialization_record();
    let initial = engine.mana_production(source).unwrap();
    assert!(initial.units().iter().all(|unit| unit.amount.get() == 0));
    unknown_hand(&mut engine, 40);
    let production = engine.mana_production(source).unwrap();
    assert_eq!(production.units()[0].amount.get(), 40);
    assert!(
        engine.objects_in(hand(&engine)).is_empty(),
        "no witness cards"
    );
    assert_eq!(engine.clone().mana_production(source).unwrap(), production);
    unknown_hand(&mut engine, 50);
    assert_eq!(
        engine.mana_production(source).unwrap().units()[0]
            .amount
            .get(),
        50
    );
    assert_eq!(
        engine.serialization_record(),
        original,
        "ephemeral query inputs change no authoritative records"
    );
}

#[test]
fn staged_queries_preserve_unknown_counts_and_add_only_observed_successors() {
    let mut engine = engine();
    unknown_hand(&mut engine, 40);
    let before = engine.serialization_record();
    let mut preview = engine.clone();
    let source = preview
        .objects_in(preview.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| preview.object_owner(*object) == Some(PlayerId(2)))
        .unwrap();
    crate::game::test_support::move_to_zone(
        &mut preview,
        source,
        ZoneKind::Hand,
        Some(PlayerId(2)),
        ObjectRole::ZoneCard,
        123,
    );
    let result = engine.query_staged_state(preview.state.clone(), |staged| {
        RuntimeQueries::player_hand_size(&staged.rules_query(), PlayerId(2))
    });
    assert_eq!(result, Some(41));
    assert_eq!(
        RuntimeQueries::player_hand_size(&engine.rules_query(), PlayerId(2)),
        Some(40)
    );
    assert_eq!(engine.serialization_record(), before);
    unknown_hand(&mut engine, u32::MAX);
    assert_eq!(
        engine.query_staged_state(preview.state.clone(), |staged| {
            RuntimeQueries::player_hand_size(&staged.rules_query(), PlayerId(2))
        }),
        None,
        "an unrepresentable count cannot wrap or become zero"
    );
}

#[test]
fn native_region_queries_keep_a_known_top_and_refuse_unknown_order() {
    let mut engine = engine();
    let location = engine.location(ZoneKind::Library, Some(PlayerId(1)));
    let object = engine.objects_in(location)[0];
    engine
        .install_cost_query_regions(BTreeMap::from([(
            location,
            RegionObjectKnowledge::partial(
                40,
                vec![ObjectReference::Live(object)],
                BTreeMap::from([(0, ObjectReference::Live(object))]),
            )
            .unwrap(),
        )]))
        .unwrap();
    let query = engine.rules_query();
    let objects = RuntimeQueries::objects_in_region(&query, location).unwrap();
    assert_eq!(objects.count(), Some(40));
    assert_eq!(
        objects.clone().top(1),
        Some(vec![ObjectReference::Live(object)])
    );
    assert_eq!(objects.clone().top(2), None);
    assert_eq!(objects.into_members(), None);
    assert_eq!(
        RuntimeQueries::objects_above_source_by_card_type_count(
            &query,
            &TargetRef::Object(object),
            &[PermanentType::Creature],
            false
        ),
        None
    );
    let mut moved = engine.clone();
    crate::game::test_support::move_to_zone(
        &mut moved,
        object,
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        123,
    );
    assert!(
        RuntimeQueries::objects_in_region(&moved.rules_query(), location).is_none(),
        "a library change cannot retain stale permitted positions"
    );
    assert_eq!(
        moved.validate_cost_query_regions(),
        Err(SimulationError::IncompleteKnowledge)
    );
}

#[test]
fn invalid_region_inputs_do_not_replace_the_admitted_domain() {
    let mut engine = engine();
    unknown_hand(&mut engine, 40);
    let battlefield = engine.location(ZoneKind::Battlefield, None);
    let object = engine.objects_in(battlefield)[0];
    assert_eq!(
        RuntimeQueries::object_in_region(
            &engine.rules_query(),
            &ObjectReference::Live(object),
            hand(&engine)
        ),
        Some(false),
        "a known object in another zone is proven absent from the partial hand"
    );
    for knowledge in [
        RegionObjectKnowledge::partial(40, vec![ObjectReference::Live(object)], BTreeMap::new())
            .unwrap(),
        RegionObjectKnowledge::complete(vec![ObjectReference::Live(object)]),
    ] {
        assert_eq!(
            engine.install_cost_query_regions(BTreeMap::from([(hand(&engine), knowledge)])),
            Err(SimulationError::InvalidObservation)
        );
    }
    assert_eq!(
        RuntimeQueries::player_hand_size(&engine.rules_query(), PlayerId(2)),
        Some(40)
    );
}

#[test]
fn native_selection_failure_returns_no_earlier_successful_proposals() {
    let mut engine = engine();
    let location = engine.location(ZoneKind::Library, Some(PlayerId(1)));
    let object = engine.objects_in(location)[0];
    engine
        .install_cost_query_regions(BTreeMap::from([(
            location,
            RegionObjectKnowledge::partial(
                40,
                vec![ObjectReference::Live(object)],
                BTreeMap::from([(0, ObjectReference::Live(object))]),
            )
            .unwrap(),
        )]))
        .unwrap();
    let player = Register::new(0, ValueType::Player);
    let region = Register::new(1, ValueType::Region);
    let amount = Register::new(2, ValueType::Int);
    let selected = Register::new(3, ValueType::ObjectSet);
    let program = Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player, region],
        captures: Vec::new(),
        required_capabilities: [
            Capability::LifeChangeProposal,
            Capability::CandidateSelection,
        ]
        .into(),
        operations: vec![
            Operation::ConstInt {
                out: amount,
                value: 2,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![player, amount],
            },
            Operation::Select {
                out: selected,
                selector: SelectorKind::TopObjectsInRegion,
                maximum: 2,
                inputs: vec![region, amount],
            },
            Operation::Return,
        ],
    };
    engine.pack.ruleset().verify(&program).unwrap();
    let before = engine.serialization_record();
    assert_eq!(
        evaluate(
            &engine.rules_query(),
            engine.pack.ruleset(),
            &program,
            vec![
                RuntimeValue::Player(PlayerId(1)),
                RuntimeValue::Region(location)
            ]
        ),
        Err(EvaluationError::UnavailableSelectorQuery(
            SelectorKind::TopObjectsInRegion
        ))
    );
    assert_eq!(engine.serialization_record(), before);
}

#[test]
fn native_region_domains_are_bound_to_the_match_and_flow() {
    let mut engine = engine();
    unknown_hand(&mut engine, 40);
    let domain = engine.cost_query_regions.as_deref().unwrap();
    let context = engine.state.active_flow_context().unwrap();
    assert!(
        domain
            .objects(MatchId([100; 16]), context, hand(&engine))
            .is_none()
    );
    let mut wrong_flow = domain.clone();
    wrong_flow.address.flow = crate::state::FlowId::from_parts(99, 1);
    assert!(
        wrong_flow
            .objects(engine.match_id(), context, hand(&engine))
            .is_none()
    );
}
