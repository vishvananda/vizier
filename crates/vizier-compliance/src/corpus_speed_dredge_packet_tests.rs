//! Recipient impact: existing draw/dredge, discover, disguise, continuous
//! subtype/turn filters, counter and regeneration shapes compose in eight set
//! cases. `ability_spec::normalization` and `characteristics::static_matching`
//! now preserve self-grants in their declared zones; max-speed conditions use
//! the owner of a nonpermanent card. The paired foundations below cover the
//! positive/negative gate and both recipients' initial, stack and exile roots.
//! No serialized vocabulary changes. Unified integration admission is unverified.
use crate::player_view_retained_cost_tests::compare_cases;

pub(crate) fn speed_graveyard_foundations_agree_through_recipient_actions() {
    compare_cases(&[
        ("foundation/max-speed/graveyard-activation-at-four", 0),
        ("foundation/max-speed/graveyard-activation-below-four", 1),
        (
            "foundation/02-casting/discover-graveyard-rejects-end-step",
            1,
        ),
    ]);
}

pub(crate) fn surveyor_agrees_through_recipient_actions() {
    compare_cases(&[("sets/DFT/leonin-surveyor", 0)]);
}

pub(crate) fn disguise_agrees_through_recipient_actions() {
    compare_cases(&[("sets/MKM/nightdrinker-moroii", 0)]);
}

pub(crate) fn discover_and_subtype_cards_agree_through_recipient_actions() {
    compare_cases(&[
        ("sets/LCI/buried-treasure", 0),
        ("sets/MSC/living-lies-of-loki", 0),
    ]);
}

pub(crate) fn dredge_cards_agree_through_recipient_actions() {
    compare_cases(&[
        ("sets/RAV/moldervine-cloak", 0),
        ("sets/RAV/shambling-shell", 0),
        ("sets/RAV/darkblast", 0),
        ("sets/RAV/golgari-grave-troll", 0),
    ]);
}

pub(crate) fn graveyard_self_grant_roots_roundtrip_before_and_after_activation() {
    // The first printed life-loss activation initializes the production boundary
    // before roots are compared; the setup descriptor itself is not a rules step.
    let source = include_str!(
        "../../../compliance/cases/foundation/max-speed/graveyard-activation-at-four.mtg"
    )
    .replace(
        "A activate $subject ability printed 3;",
        "A activate $subject ability printed 3 hold;\nA pass priority; B pass priority;",
    );
    let compiler = crate::CasePackCompiler::for_named_cards(&[]).unwrap();
    let parsed = crate::parse_input(&source, "graveyard-speed-roots.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let input = crate::elaborate_input(parsed, &pack).unwrap();
    let count = input.actions.len();
    for prefix in [1, count - 3, count - 2, count] {
        let mut partial = input.clone();
        partial.actions.truncate(prefix);
        let fixture = crate::build_fixture(&input, pack.clone()).unwrap();
        let executed = crate::execute_fixture(fixture, &partial).unwrap();
        assert_eq!(
            executed.report.category,
            crate::CaseCategory::Legal,
            "prefix {prefix}: {:?}",
            executed.report
        );
        let engine = executed.fixture.engine;
        assert_roots(&engine);
    }
}

fn assert_roots(engine: &vizier_magic::MagicEngine) {
    use crate::player_view_sequence_tests::{checkpoint, truth};
    let restored = checkpoint(engine);
    for recipient in engine.players() {
        let graph = engine.semantic_reference_graph(recipient).unwrap();
        let mut hypothesis = truth(engine, &graph);
        for player in engine.players() {
            hypothesis.outside_game.insert(
                player,
                engine
                    .semantic_reference_graph(player)
                    .unwrap()
                    .recipient_outside_game,
            );
        }
        // These fixtures retain every card drawn this turn, at the end of the
        // foreign hand. Supply that private assignment as a test hypothesis;
        // the recipient graph itself must keep each drawn identity anonymous.
        for fact in &graph.rules_history {
            if let vizier_magic::state::HistoryFactKind::Drew {
                player,
                card: None,
                ordinal,
            } = fact.kind
                && player != recipient
            {
                let drawn = graph
                    .players
                    .iter()
                    .find(|row| row.id == player)
                    .unwrap()
                    .turn_usage
                    .cards_drawn
                    .get();
                let count = usize::try_from(drawn).unwrap();
                let slot =
                    hypothesis.hands[&player].len() - count + usize::try_from(ordinal).unwrap() - 1;
                hypothesis
                    .drawn_hand_slots
                    .entry(player)
                    .or_default()
                    .insert(ordinal, u32::try_from(slot).unwrap());
            }
        }
        let decoded = vizier_magic_wire::decode_reference_graph(
            &vizier_magic_wire::encode_reference_graph(&graph).unwrap(),
            engine.card_pack(),
        )
        .unwrap();
        assert_eq!(decoded, graph);
        let root = vizier_magic::MagicEngine::from_semantic_graph(
            vizier_core::MatchId([248; 16]),
            [248; 32],
            engine.card_pack().clone(),
            &decoded,
            &hypothesis,
        );
        // Before payment, the opponent has no right to the payer's unannounced
        // ability/choices. Preserve the existing refusal for that private
        // continuation; both recipients rebuild after the announcement commits.
        if engine
            .pending_payment()
            .is_some_and(|pending| pending.player != recipient)
            && graph.pending_payment.is_none()
        {
            assert!(matches!(
                root,
                Err(vizier_magic::SimulationError::IncompleteKnowledge)
            ));
        } else {
            let root = root.unwrap_or_else(|error| panic!("{recipient:?}: {error:?}"));
            assert_eq!(root.semantic_reference_graph(recipient).unwrap(), graph);
        }
        assert_eq!(restored.semantic_reference_graph(recipient).unwrap(), graph);
    }
}

pub(crate) fn surveyor_payment_and_exiled_source_preserve_recipient_boundaries() {
    use crate::player_view_sequence_tests::{pass, payment, submit};
    use vizier_magic::{AbilityActivation, MagicCommand};
    let source = include_str!("../../../compliance/cases/sets/DFT/leonin-surveyor.mtg");
    let compiler = crate::CasePackCompiler::for_named_cards(&[
        "Leonin Surveyor",
        "Onyx Goblet",
        "Thran Dynamo",
        "Balduvian Bears",
        "Urza's Bauble",
        "Plains",
        "Island",
        "Swamp",
        "Mountain",
        "Forest",
    ])
    .unwrap();
    let parsed = crate::parse_input(source, "surveyor-payment-root.mtg").unwrap();
    let pack = compiler.compile_fixture(&parsed).unwrap();
    let mut input = crate::elaborate_input(parsed, &pack).unwrap();
    input.actions.pop();
    let fixture = crate::build_fixture(&input, pack).unwrap();
    let mut executed = crate::execute_fixture(fixture, &input).unwrap();
    assert_eq!(executed.report.category, crate::CaseCategory::Legal);
    assert_roots(&executed.fixture.engine);
    let player = executed.fixture.players["A"];
    let source = executed.fixture.objects["surveyor"];
    submit(
        &mut executed.fixture.engine,
        player,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 2,
            },
        },
    );
    assert!(executed.fixture.engine.pending_payment().is_some());
    assert_roots(&executed.fixture.engine);
    payment(&mut executed.fixture.engine, true);
    assert_roots(&executed.fixture.engine);
    pass(&mut executed.fixture.engine);
    pass(&mut executed.fixture.engine);
    assert_roots(&executed.fixture.engine);
}
