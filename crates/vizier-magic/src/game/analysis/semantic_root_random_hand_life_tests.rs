//! A revealed random card stays bound through either life-payment answer.

use super::{choice_futures::every_answer, projected_view, truth};
use crate::game::analysis::simulation_actions::Context;
use crate::game::in_flight::InFlightStage;
use crate::game::test_support::Driver;
use crate::state::ZoneKind;
use crate::{
    AbilityActivation, AnalysisHandle, CardPack, MagicCommand, MagicEngine, MagicOutcome,
    PuzzleCard, PuzzleSetup, SemanticObjectChoiceOrigin, Target,
};
use std::sync::OnceLock;
use vizier_core::{MatchId, PlayerId};

const CASTER: PlayerId = PlayerId(1);
const CHOOSER: PlayerId = PlayerId(2);

fn pending(card: &str, twin: bool) -> MagicEngine {
    static PACK: OnceLock<CardPack> = OnceLock::new();
    let pack = PACK
        .get_or_init(|| {
            let source = std::fs::read_to_string(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/cards/player-view-random-hand-life.jsonl"
            ))
            .unwrap();
            CardPack::from_json_lines(&source).unwrap()
        })
        .clone();
    let mut rows = vec![
        ("Wand of Ith", CASTER, ZoneKind::Battlefield),
        ("Forest", CASTER, ZoneKind::Battlefield),
        ("Forest", CASTER, ZoneKind::Battlefield),
        ("Forest", CASTER, ZoneKind::Battlefield),
        (
            if twin { "Forest" } else { "Island" },
            CASTER,
            ZoneKind::Hand,
        ),
        (card, CHOOSER, ZoneKind::Hand),
        (card, CHOOSER, ZoneKind::Hand),
    ];
    for player in [CASTER, CHOOSER] {
        let hidden = if twin && player == CASTER {
            "Island"
        } else {
            "Forest"
        };
        rows.extend(std::iter::repeat_n((hidden, player, ZoneKind::Library), 6));
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([249; 16]),
        [250; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards: rows
                .into_iter()
                .map(|(name, owner, zone)| PuzzleCard {
                    definition: pack.id_for_name(name).unwrap(),
                    owner,
                    zone,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                })
                .collect(),
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    for activation in engine.available_mana_abilities(CASTER) {
        driver.commit(
            &mut engine,
            CASTER,
            MagicCommand::ActivateManaAbility { activation },
        );
    }
    let source = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == pack.id_for_name("Wand of Ith"))
        .unwrap();
    let outcome = driver.submit(
        &mut engine,
        CASTER,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
        String::new(),
    );
    let MagicOutcome::Suspended(targets) = outcome else {
        panic!("Wand target: {outcome:?}");
    };
    driver.commit(
        &mut engine,
        CASTER,
        targets.choose_single(Target::Player(CHOOSER)).unwrap(),
    );
    for _ in 0..2 {
        let outcome = driver.pass_holder(&mut engine);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectChoice(_)
            ),
            "{outcome:?}"
        );
        if engine.pending_object_choice_decision().is_some() {
            engine.validate_in_flight().unwrap();
            return engine;
        }
    }
    panic!("Wand life choice not reached");
}

#[test]
fn revealed_random_hand_roots_preserve_both_payment_and_discard_futures() {
    for (name, life) in [("Forest", 1), ("Grizzly Bears", 2)] {
        let engine = pending(name, false);
        let graph = projected_view(&engine, CHOOSER).recipient().graph().clone();
        let choice = graph.pending_object_choice.as_ref().unwrap();
        assert_eq!(
            choice.origin,
            SemanticObjectChoiceOrigin::EvaluatedRandomHandLife
        );
        // The second priority pass opens this choice; its issuer is distinct
        // from the controller of the resolving Wand ability.
        assert_eq!(choice.command_player, CHOOSER);
        assert_eq!(choice.decision_player, CHOOSER);
        assert_eq!(choice.candidates.len(), 1);
        assert_eq!(choice.chosen.len(), 1);
        let other = projected_view(&engine, CASTER);
        assert!(other.recipient().graph().pending_object_choice.is_none());
        assert_eq!(other.recipient().graph().visible_other_hands.len(), 1);
        let futures = every_answer(&engine, CHOOSER, 2);
        let mut outcomes = futures
            .iter()
            .map(|future| {
                assert!(future.in_flight.is_none());
                let hand = future
                    .objects_in(future.location(ZoneKind::Hand, Some(CHOOSER)))
                    .len();
                (future.player(CHOOSER).unwrap().life.get(), hand)
            })
            .collect::<Vec<_>>();
        outcomes.sort_unstable();
        assert_eq!(outcomes, vec![(20 - life, 2), (20, 1)]);
        let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
            MatchId([247; 16]),
            [248; 32],
            engine.pack.clone(),
            &graph,
            &truth(&engine, &graph),
        )
        .unwrap();
        let (context, _) = Context::semantic_seed(&root, &bindings, CHOOSER).unwrap();
        assert_eq!(super::super::export(&root, &context).unwrap(), graph);
        let selected = bindings[&choice.chosen[0]];
        assert_eq!(
            root.recipient_definition(CASTER, selected),
            root.card_definition(selected)
        );
        assert_eq!(
            projected_view(&root, CASTER)
                .recipient()
                .graph()
                .visible_other_hands
                .len(),
            1
        );
        let before = root.rules_query().rng_snapshot();
        let _ = projected_view(&root, CHOOSER);
        assert_eq!(root.rules_query().rng_snapshot(), before);
    }
}

#[test]
fn random_hand_life_rejects_forged_subjects_domains_and_origins() {
    let engine = pending("Forest", false);
    let graph = projected_view(&engine, CHOOSER).recipient().graph().clone();
    for mutation in 0..8 {
        let mut forged = graph.clone();
        let choice = forged.pending_object_choice.as_mut().unwrap();
        match mutation {
            0 => choice.origin = SemanticObjectChoiceOrigin::Direct,
            1 => choice.origin = SemanticObjectChoiceOrigin::EvaluatedDiscard,
            2 => choice.chosen.clear(),
            3 => choice.chosen.push(choice.chosen[0]),
            4 => choice.chosen[0] = choice.candidates[0],
            5 => choice.candidates[0] = choice.chosen[0],
            6 => choice.command_player = PlayerId(u32::MAX),
            7 => choice.chosen[0] = AnalysisHandle(u64::MAX),
            _ => unreachable!(),
        }
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([247; 16]),
                [248; 32],
                engine.pack.clone(),
                &forged,
                &truth(&engine, &graph),
            )
            .is_err(),
            "forgery {mutation}"
        );
    }
    let mut forged = engine.serialization_record();
    let cursor = forged.in_flight.as_mut().unwrap();
    let InFlightStage::ObjectChoice { candidates, chosen } = &mut cursor.stage else {
        unreachable!()
    };
    chosen[0] = candidates[0];
    cursor.refresh_hash();
    assert!(MagicEngine::from_serialization_record(engine.pack.clone(), forged).is_err());
}

#[test]
fn random_hand_life_export_keeps_unrevealed_cards_and_libraries_private() {
    let first = pending("Grizzly Bears", false);
    let second = pending("Grizzly Bears", true);
    assert_eq!(
        projected_view(&first, CHOOSER),
        projected_view(&second, CHOOSER)
    );
    let caster = projected_view(&first, CASTER);
    let graph = caster.recipient().graph();
    assert!(graph.pending_object_choice.is_none());
    assert_eq!(graph.visible_other_hands.len(), 1);
    assert_eq!(
        first
            .objects_in(first.location(ZoneKind::Hand, Some(CHOOSER)))
            .len(),
        2
    );
}
