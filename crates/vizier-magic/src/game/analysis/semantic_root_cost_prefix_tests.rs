use super::*;
use crate::AnalysisHandle;
use crate::recipient::knowledge_batch::RecipientKnowledge;
use crate::state::{ObjectReference, RuleTag, RulesSource};

struct CostFactsOnly;

impl crate::RecipientHypothesisSource for CostFactsOnly {
    fn sample_root(
        &self,
        _: &CardPack,
        _: &crate::SemanticReferenceGraph,
        _: &RecipientKnowledge,
        _: &std::collections::BTreeMap<PlayerId, crate::SemanticHiddenRights>,
        _: [u8; 32],
    ) -> Result<crate::SemanticRootHypothesis, crate::SimulationError> {
        Err(crate::SimulationError::UnsupportedProfile)
    }

    fn payment_root(
        &self,
        pack: &CardPack,
        graph: &crate::SemanticReferenceGraph,
        knowledge: &RecipientKnowledge,
        rights: &std::collections::BTreeMap<PlayerId, crate::SemanticHiddenRights>,
        _: [u8; 32],
    ) -> Result<crate::RecipientPaymentRoot, crate::SimulationError> {
        crate::RecipientPaymentFacts::from_view(pack, graph, knowledge, rights)
            .map(crate::RecipientPaymentRoot::Facts)
    }
}

fn game() -> MagicEngine {
    let pack = crate::game::test_support::supported_playtest_pack();
    let forest = pack.id_for_oracle(FOREST).expect("Forest");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("Mountain");
    let topology = crate::state::TopologyDescriptor::standard_two_player(
        [PlayerId(1), PlayerId(2)],
        20_i64.into(),
    );
    MagicEngine::new_with_topology(
        MatchId([185; 16]),
        [186; 32],
        pack,
        &topology,
        vec![
            (PlayerId(1), vec![forest; 10]),
            (PlayerId(2), vec![mountain; 10]),
        ],
        3,
    )
    .expect("match")
}

fn game_with_payable_spell(opponent_unknown: &str) -> MagicEngine {
    let pack = crate::game::test_support::supported_playtest_pack();
    let forest = pack.id_for_oracle(FOREST).expect("Forest");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("Mountain");
    let hidden = pack.id_for_name(opponent_unknown).expect("hidden card");
    let sol_ring = pack.id_for_name("Sol Ring").expect("Sol Ring");
    MagicEngine::new_with_opening_hands(
        MatchId([185; 16]),
        [186; 32],
        pack,
        [
            (
                PlayerId(1),
                std::iter::repeat_n(forest, 7)
                    .chain([sol_ring, forest, forest])
                    .collect(),
            ),
            (
                PlayerId(2),
                std::iter::repeat_n(hidden, 5)
                    .chain(std::iter::repeat_n(mountain, 5))
                    .collect(),
            ),
        ],
        3,
    )
    .expect("match with Sol Ring in the opening hand")
}

fn grant_library_card(
    engine: &mut MagicEngine,
    depth: usize,
    spec: &crate::game::knowledge::ObjectKnowledgeSpec,
) {
    let library = engine.objects_in(engine.location(ZoneKind::Library, Some(PlayerId(2))));
    let object = library[library.len() - 1 - depth];
    let source = RulesSource::Rule(RuleTag(104));
    let events = crate::game::knowledge::objects_mutations_with(
        engine.rules_query(),
        &source,
        &[PlayerId(1)],
        &[object],
        spec,
    )
    .expect("knowledge grant");
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(1_000 + depth as u64),
        actor: ActorId(1),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: CommandOrigin::System,
    };
    let outcome = engine.commit(meta, source, events);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
}

fn reveal_position(engine: &mut MagicEngine, depth: usize) {
    grant_library_card(
        engine,
        depth,
        &crate::game::knowledge::ObjectKnowledgeSpec::SELECTED_POSITION,
    );
}

fn reveal_member(engine: &mut MagicEngine, depth: usize) {
    grant_library_card(
        engine,
        depth,
        &crate::game::knowledge::ObjectKnowledgeSpec {
            facts: crate::state::KnowledgeMask(
                crate::state::KnowledgeMask::EXISTENCE.0
                    | crate::state::KnowledgeMask::DEFINITION.0
                    | crate::state::KnowledgeMask::FACE.0,
            ),
            duration: crate::state::Duration::Permanent,
        },
    );
}

fn cost_root(
    engine: &MagicEngine,
) -> Result<
    (
        MagicEngine,
        std::collections::BTreeMap<crate::AnalysisHandle, vizier_core::ObjectId>,
    ),
    crate::SimulationError,
> {
    let view = projected_view(engine, PlayerId(1));
    let facts = crate::RecipientPaymentFacts::from_view(
        engine.card_pack(),
        view.recipient().graph(),
        view.recipient().knowledge(),
        view.recipient().rights(),
    )?;
    MagicEngine::from_payment_facts_with_bindings(
        MatchId([187; 16]),
        [188; 32],
        engine.card_pack().clone(),
        view.recipient().graph(),
        &facts,
    )
}

#[test]
fn cost_root_binds_known_top_over_unknown_library_cards() {
    let mut engine = game();
    reveal_position(&mut engine, 0);
    let original = projected_view(&engine, PlayerId(1));
    assert_eq!(original.recipient().graph().visible_library.len(), 1);
    let (root, bindings) = cost_root(&engine).expect("known top prefix");
    let library = root.objects_in(root.location(ZoneKind::Library, Some(PlayerId(2))));
    assert_eq!(library.len(), 1, "unknown slots receive no physical cards");
    let shown = &original.recipient().graph().visible_library[0];
    assert_eq!(bindings.get(&shown.handle), Some(&library[0]));
    let context = root.state.active_flow_context().unwrap();
    assert_eq!(
        root.cost_query_regions.as_ref().unwrap().count(
            root.match_id(),
            context,
            root.location(ZoneKind::Library, Some(PlayerId(2)))
        ),
        Some(7)
    );
    let rebuilt = root.semantic_reference_graph(PlayerId(1)).unwrap();
    assert_eq!(rebuilt.visible_library[0].definition, shown.definition);
    assert_eq!(rebuilt.visible_library[0].depth, shown.depth);
}

#[test]
fn cost_root_keeps_a_known_library_member_unpositioned() {
    let mut engine = game();
    reveal_member(&mut engine, 0);
    let original = projected_view(&engine, PlayerId(1));
    assert!(original.recipient().graph().visible_library.is_empty());
    let mountain = engine.card_pack().id_for_oracle(MOUNTAIN).unwrap();
    assert_eq!(
        original.recipient().rights()[&PlayerId(2)].library_members[&mountain],
        1
    );
    let (root, _) = cost_root(&engine).expect("known member cost root");
    let location = root.location(ZoneKind::Library, Some(PlayerId(2)));
    assert_eq!(root.objects_in(location).len(), 1);
    let context = root.state.active_flow_context().unwrap();
    let domain = root.cost_query_regions.as_ref().unwrap();
    assert_eq!(domain.count(root.match_id(), context, location), Some(7));
    assert!(
        domain
            .objects(root.match_id(), context, location)
            .unwrap()
            .top(1)
            .is_none(),
        "known membership cannot claim the top position"
    );
    assert!(root.semantic_reference_graph(PlayerId(1)).is_err());
}

#[test]
fn cost_root_binds_a_position_below_an_unknown_gap() {
    let mut engine = game();
    reveal_position(&mut engine, 1);
    let original = projected_view(&engine, PlayerId(1));
    let shown = &original.recipient().graph().visible_library[0];
    assert_eq!(shown.depth, 1);
    let (root, bindings) = cost_root(&engine).expect("known position below unknown top");
    let location = root.location(ZoneKind::Library, Some(PlayerId(2)));
    let physical = root.objects_in(location);
    assert_eq!(physical.len(), 1, "unknown slots receive no physical cards");
    assert_eq!(bindings.get(&shown.handle), Some(&physical[0]));
    let context = root.state.active_flow_context().unwrap();
    let domain = root.cost_query_regions.as_ref().unwrap();
    let objects = domain
        .objects(root.match_id(), context, location)
        .expect("partial library");
    assert_eq!(
        objects.positions().get(&1),
        Some(&ObjectReference::Live(physical[0]))
    );
    assert!(objects.clone().top(1).is_none(), "top card stays unknown");
    assert!(
        objects.top(2).is_none(),
        "a range including the unknown top cannot claim a card"
    );
    assert_eq!(domain.count(root.match_id(), context, location), Some(7));
    assert!(
        root.semantic_reference_graph(PlayerId(1)).is_err(),
        "the compact cost witness cannot publish its physical depth"
    );
    assert!(try_projected_view(&root, PlayerId(1)).is_err());
}

fn assert_cost_preparation_with_library_grant(grant: fn(&mut MagicEngine, usize), depth: usize) {
    let mut expected = None;
    for opponent_unknown in ["Forest", "Mountain"] {
        let mut engine = game_with_payable_spell(opponent_unknown);
        let forest = engine.card_pack().id_for_oracle(FOREST).expect("Forest");
        let land = engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
            .iter()
            .find(|object| engine.card_definition(**object) == Some(forest))
            .expect("opening Forest");
        let meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(1),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        };
        assert!(matches!(
            engine.submit(meta, MagicCommand::PlayLand { object: *land }),
            MagicOutcome::Committed(_)
        ));
        grant(&mut engine, depth);
        let before = engine.state.canonical_hash();
        let view = projected_view(&engine, PlayerId(1));
        let request = view
            .recipient()
            .search_request(&CostFactsOnly, &[], 1, [189; 32]);
        let prepared = crate::prepare_recipient_interactions(
            engine.card_pack(),
            &request,
            view.view(),
            crate::PaymentPlanningLimits {
                outcome_scope: crate::PaymentOutcomeScope::CostBoundary,
                ..Default::default()
            },
        )
        .expect("prepare from facts");
        let payable = prepared
            .payments
            .iter()
            .find(|offer| {
                offer
                    .report
                    .as_ref()
                    .is_ok_and(|report| report.plan.is_some())
            })
            .expect("payable spell with partial opponent library");
        assert!(payable.action.is_some());
        let comparison = payable.comparison_key.expect("payment comparison");
        let payment = payable
            .report
            .as_ref()
            .unwrap()
            .plan
            .as_ref()
            .unwrap()
            .decision
            .steps
            .clone();
        let after = prepared
            .mana
            .into_iter()
            .find_map(|preview| preview.after.ok())
            .expect("mana preview");
        let issued_library = view
            .view()
            .zones
            .iter()
            .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(PlayerId(2)))
            .expect("issued opponent library");
        let quoted_library = after
            .zones
            .iter()
            .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(PlayerId(2)))
            .expect("quoted opponent library");
        assert_eq!(quoted_library.count, issued_library.count);
        assert_eq!(
            quoted_library.cards,
            issued_library
                .cards
                .iter()
                .map(|card| AnalysisHandle(card.handle))
                .collect::<Vec<_>>()
        );
        assert_eq!(engine.state.canonical_hash(), before);
        let result = (view, payable.offer_id, comparison, payment);
        if let Some(expected) = &expected {
            assert_eq!(
                &result, expected,
                "unknown opponent cards cannot change the quote"
            );
        } else {
            expected = Some(result);
        }
    }
}

#[test]
fn cost_preparation_accepts_a_known_position_below_an_unknown_gap() {
    assert_cost_preparation_with_library_grant(reveal_position, 1);
}

#[test]
fn cost_preparation_accepts_unpositioned_library_members() {
    assert_cost_preparation_with_library_grant(reveal_member, 0);
}
