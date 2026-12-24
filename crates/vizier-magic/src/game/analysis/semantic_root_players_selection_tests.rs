//! Players who each choose a card of their hand: a viewer learns no earlier
//! answer, and cannot tell a hand without a fitting card from a declined offer
//! (rules 101.4a and 400.2).
use super::{projected_view, truth};
use crate::game::analysis::simulation_actions::Context;
use crate::state::ZoneKind;
use crate::{
    CardPack, CommandOrigin, MagicCommand, MagicCommandMeta, MagicEngine, MagicOutcome,
    ManaAbilityActivation, ManaPaymentChoice, PaymentSelection, PuzzleCard, PuzzleSetup,
    SemanticConcealedGroupAnswer,
};
use std::sync::OnceLock;
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000f101","name":"Hand Offer","layout":"normal","mana_cost":"{G}","type_line":"Sorcery","oracle_text":"Each player may put a creature card from their hand onto the battlefield.","keywords":[]}
{"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"{T}: Add {G}."}
{"oracle_id":"14c8f55d-d177-4c25-a931-ebeb9e6062a0","name":"Grizzly Bears","layout":"normal","mana_cost":"{1}{G}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2","keywords":[]}
{"oracle_id":"342199e0-15b6-4824-83da-25caef2592b3","name":"Hill Giant","layout":"normal","mana_cost":"{3}{R}","type_line":"Creature — Giant","oracle_text":"","power":"3","toughness":"3","keywords":[]}"#;

fn submit(
    engine: &mut MagicEngine,
    player: PlayerId,
    id: u64,
    command: MagicCommand,
) -> MagicOutcome {
    let command_id = engine
        .in_flight
        .as_ref()
        .map_or(ClientCommandId(id), |cursor| cursor.meta.command_id);
    engine.submit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id,
            actor: ActorId(u64::from(player.0)),
            player,
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        },
        command,
    )
}

/// The first player casts the offer with `held` in hand, and is asked.
fn pending(held: [&str; 2]) -> MagicEngine {
    static PACK: OnceLock<CardPack> = OnceLock::new();
    let pack = PACK
        .get_or_init(|| CardPack::from_json_lines(CARDS).expect("small pack"))
        .clone();
    let card = |name: &str, owner, zone| PuzzleCard {
        definition: pack.id_for_name(name).expect("definition"),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let first = PlayerId(1);
    let second = PlayerId(2);
    let mut cards = vec![card("Hand Offer", first, ZoneKind::Hand)];
    cards.extend(held.map(|name| card(name, first, ZoneKind::Hand)));
    cards.push(card("Grizzly Bears", second, ZoneKind::Hand));
    cards.push(card("Forest", second, ZoneKind::Hand));
    cards.push(card("Forest", first, ZoneKind::Battlefield));
    for player in [first, second] {
        cards.extend((0..3).map(|_| card("Forest", player, ZoneKind::Library)));
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([41; 16]),
        [42; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("puzzle");
    let spell = engine.objects_in(engine.location(ZoneKind::Hand, Some(first)))[0];
    let outcome = submit(
        &mut engine,
        first,
        50,
        MagicCommand::CastSpell { object: spell },
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "{outcome:?}"
    );
    let payment = engine.pending_payment().expect("payment");
    let sources = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .map(|source| ManaAbilityActivation {
            source,
            ability_ordinal: 0,
            mana_kind: None,
            sacrifice: None,
            counters_removed: None,
        })
        .collect();
    let outcome = submit(
        &mut engine,
        first,
        50,
        MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::Pay(PaymentSelection {
                sources,
                ..Default::default()
            }),
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    for (player, id) in [(first, 51), (second, 52)] {
        let outcome = submit(&mut engine, player, id, MagicCommand::PassPriority);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
            ),
            "{outcome:?}"
        );
    }
    engine
}

fn choose(engine: &mut MagicEngine, slots: &[usize]) {
    let choice = engine
        .pending_object_group_decision()
        .expect("group choice");
    let objects = slots.iter().map(|slot| choice.candidates[*slot]).collect();
    let outcome = submit(engine, choice.player, 60, choice.choose(objects).unwrap());
    assert!(
        matches!(
            outcome,
            MagicOutcome::SuspendedObjectGroup(_) | MagicOutcome::Committed(_)
        ),
        "{outcome:?}"
    );
}

/// The second player's graph holds no answer of the first player, and its root
/// rebuilds with the first player's answer as a guess.
fn assert_root(engine: &MagicEngine, hand_slots: Vec<u32>) {
    let graph = engine
        .semantic_reference_graph(PlayerId(2))
        .expect("recipient graph");
    let waiting = graph
        .pending_object_group
        .as_ref()
        .expect("second player choice");
    assert!(waiting.prior.is_empty(), "a hand answer is not a fact");
    assert_eq!(waiting.candidates.len(), 1);
    let mut hypothesis = truth(engine, &graph);
    hypothesis.concealed_group_answers.insert(
        0,
        SemanticConcealedGroupAnswer {
            player: PlayerId(1),
            hand_slots,
        },
    );
    let (restored, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([43; 16]),
        [44; 32],
        engine.pack.clone(),
        &graph,
        &hypothesis,
    )
    .expect("recipient root");
    let (context, _) = Context::semantic_seed(&restored, &bindings, graph.viewer).unwrap();
    assert_eq!(
        crate::game::analysis::semantic_references::export(&restored, &context).unwrap(),
        graph
    );
}

#[test]
fn a_hand_without_a_fitting_card_looks_like_a_declined_offer() {
    let mut views = Vec::new();
    for (held, fitting) in [("Forest", 0), ("Grizzly Bears", 1)] {
        let mut engine = pending(["Forest", held]);
        let choice = engine
            .pending_object_group_decision()
            .expect("the first player is asked");
        assert_eq!(choice.player, PlayerId(1));
        assert_eq!(choice.candidates.len(), fitting);
        choose(&mut engine, &[]);
        assert_eq!(
            engine.pending_object_group_decision().unwrap().player,
            PlayerId(2)
        );
        views.push(projected_view(&engine, PlayerId(2)));
        assert_root(&engine, Vec::new());
    }
    assert_eq!(views[0], views[1]);
}

#[test]
fn the_next_view_does_not_hold_the_earlier_hand_card() {
    let mut views = Vec::new();
    for slot in [0_usize, 1] {
        let mut engine = pending(["Grizzly Bears", "Hill Giant"]);
        choose(&mut engine, &[slot]);
        views.push(projected_view(&engine, PlayerId(2)));
        assert_root(&engine, vec![u32::try_from(slot).unwrap()]);
    }
    assert_eq!(views[0], views[1]);
}
