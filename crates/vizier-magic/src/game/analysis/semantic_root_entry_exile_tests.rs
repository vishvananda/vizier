//! A chooser's public graveyard selection survives its entry-counter prompt.
use super::{choice_futures::every_answer, projected_view, truth};
use crate::game::test_support::Driver;
use crate::state::ZoneKind;
use crate::{
    CardPack, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SemanticPendingSubject,
};
use std::sync::OnceLock;
use vizier_core::{MatchId, ObjectId, PlayerId};

const CHOOSER: PlayerId = PlayerId(1);
const OTHER: PlayerId = PlayerId(2);

fn scene(twin: bool) -> MagicEngine {
    static PACK: OnceLock<CardPack> = OnceLock::new();
    let pack = PACK
        .get_or_init(|| {
            let source = std::fs::read_to_string(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../fixtures/cards/player-view-entry-exile.jsonl"
            ))
            .unwrap();
            CardPack::from_json_lines(&source).unwrap()
        })
        .clone();
    let mut rows = vec![
        ("Frankenstein's Monster", CHOOSER, ZoneKind::Hand),
        ("Forest", CHOOSER, ZoneKind::Hand),
        ("Grizzly Bears", CHOOSER, ZoneKind::Graveyard),
        ("Grizzly Bears", CHOOSER, ZoneKind::Graveyard),
        ("Llanowar Elves", CHOOSER, ZoneKind::Graveyard),
        ("Swamp", CHOOSER, ZoneKind::Battlefield),
        ("Swamp", CHOOSER, ZoneKind::Battlefield),
        ("Forest", CHOOSER, ZoneKind::Battlefield),
        ("Forest", CHOOSER, ZoneKind::Battlefield),
        (
            if twin { "Island" } else { "Forest" },
            OTHER,
            ZoneKind::Hand,
        ),
    ];
    for player in [CHOOSER, OTHER] {
        rows.extend(std::iter::repeat_n(
            (
                if twin && player == OTHER {
                    "Island"
                } else {
                    "Forest"
                },
                player,
                ZoneKind::Library,
            ),
            6,
        ));
    }
    MagicEngine::new_puzzle(
        MatchId([252; 16]),
        [252; 32],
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
    .unwrap()
}

fn pending(twin: bool) -> MagicEngine {
    let mut engine = scene(twin);
    let mut driver = Driver::new();
    for activation in engine.available_mana_abilities(CHOOSER) {
        driver.commit(
            &mut engine,
            CHOOSER,
            MagicCommand::ActivateManaAbility { activation },
        );
    }
    let definition = engine.pack.id_for_name("Frankenstein's Monster").unwrap();
    let object = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(CHOOSER)))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(definition))
        .unwrap();
    let outcome = driver.submit(
        &mut engine,
        CHOOSER,
        MagicCommand::CastSpell { object },
        String::new(),
    );
    let MagicOutcome::SuspendedVariables(variables) = outcome else {
        panic!("cast X: {outcome:?}")
    };
    driver.commit(
        &mut engine,
        CHOOSER,
        variables
            .choose(crate::state::VariableId(0), 2.into())
            .unwrap(),
    );
    driver.pass_holder(&mut engine);
    let outcome = driver.pass_holder(&mut engine);
    assert!(
        matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)),
        "{outcome:?}"
    );
    engine.validate_in_flight().unwrap();
    engine
}

fn chosen() -> MagicEngine {
    let mut engine = pending(false);
    let group = engine.pending_object_group_decision().unwrap();
    let mut driver = Driver::new();
    driver.next_command = engine.in_flight.as_ref().unwrap().meta.command_id.0;
    let outcome = driver.submit(
        &mut engine,
        CHOOSER,
        group.choose(group.candidates[..2].to_vec()).unwrap(),
        String::new(),
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedVariables(_)),
        "{outcome:?}"
    );
    engine.validate_in_flight().unwrap();
    engine
}

#[test]
fn entry_exile_roots_preserve_every_selection_and_counter_checkpoint_future() {
    crate::game::resolution_evaluation::devour::amplify_tests::amplify_optional_multipliers_and_effect_entry_replay();
    crate::game::resolution_evaluation::devour::amplify_tests::amplify_matches_either_creature_type_counts_cards_once_and_rejects_near_misses();
    crate::game::resolution_evaluation::devour::tests::devour_optional_multipliers_and_effect_entry_replay();
    let engine = pending(false);
    for variables in every_answer(&engine, CHOOSER, 3) {
        let graph = projected_view(&variables, CHOOSER)
            .recipient()
            .graph()
            .clone();
        let pending = graph.pending_variables.as_ref().unwrap();
        assert!(pending.prior.is_empty());
        assert_eq!(pending.announcement.ordered.len(), 4);
        assert_eq!(
            variables
                .objects_in(variables.location(ZoneKind::Exile, None))
                .len(),
            2
        );
        for entered in every_answer(&variables, CHOOSER, 9) {
            assert!(entered.in_flight.is_none());
            assert_eq!(
                entered
                    .objects_in(entered.location(ZoneKind::Graveyard, Some(CHOOSER)))
                    .len(),
                1
            );
            assert_eq!(
                entered
                    .objects_in(entered.location(ZoneKind::Exile, None))
                    .len(),
                2
            );
            assert_eq!(
                entered
                    .objects_in(entered.location(ZoneKind::Battlefield, None))
                    .len(),
                5
            );
            let definition = entered.pack.id_for_name("Frankenstein's Monster").unwrap();
            let object = entered
                .objects_in(entered.location(ZoneKind::Battlefield, None))
                .iter()
                .find(|object| entered.card_definition(**object) == Some(definition))
                .unwrap();
            assert_eq!(
                entered
                    .state
                    .objects()
                    .get(*object)
                    .unwrap()
                    .counters
                    .values()
                    .map(|value| value.get())
                    .sum::<i64>(),
                2
            );
        }
    }
}

#[test]
fn entry_counter_history_is_chooser_only_and_rejects_forged_rows_and_answers() {
    let engine = chosen();
    let graph = projected_view(&engine, CHOOSER).recipient().graph().clone();
    let other = projected_view(&engine, OTHER);
    assert!(other.recipient().graph().pending_variables.is_none());
    assert!(graph.visible_other_hands.is_empty());
    let twin = pending(true);
    let regular = pending(false);
    assert_eq!(
        projected_view(&twin, CHOOSER),
        projected_view(&regular, CHOOSER)
    );
    let alien = graph.recipient_hand[0].handle;
    for mutation in 0..9 {
        let mut forged = graph.clone();
        let variables = forged.pending_variables.as_mut().unwrap();
        let receipt = &mut variables.announcement.ordered;
        match mutation {
            0 => receipt.clear(),
            1 => receipt.push(receipt[0]),
            2 => receipt[3] = receipt[1],
            3 => receipt.swap(1, 3),
            4 => receipt[0] = receipt[1],
            5 => receipt[2] = receipt[0],
            6 => variables.decision_player = OTHER,
            7 => variables.variables[0].maximum = 4.into(),
            8 => variables.subject = SemanticPendingSubject::Cast(alien),
            _ => unreachable!(),
        }
        assert!(
            MagicEngine::from_semantic_graph(
                MatchId([253; 16]),
                [253; 32],
                engine.pack.clone(),
                &forged,
                &truth(&engine, &forged)
            )
            .is_err(),
            "accepted entry mutation {mutation}"
        );
    }
}

#[test]
fn native_entry_counter_cursor_rejects_duplicate_foreign_and_extra_history() {
    crate::game::resolution_evaluation::devour::amplify_tests::repeated_amplify_reuses_reveals_and_rejects_foreign_or_duplicate_choices();
    crate::game::resolution_evaluation::devour::tests::repeated_devour_uses_each_sacrifice_once_and_rejects_foreign_or_duplicate_choices();
    let engine = chosen();
    let alien: ObjectId = engine.objects_in(engine.location(ZoneKind::Hand, Some(CHOOSER)))[0];
    for mutation in 0..4 {
        let mut forged = engine.clone();
        let cursor = forged.in_flight.as_mut().unwrap();
        let crate::game::in_flight::InFlightStage::Variables { choices, .. } = &mut cursor.stage
        else {
            panic!("expected counter choices");
        };
        let receipt = &mut choices.ordered_objects;
        match mutation {
            0 => receipt[3] = receipt[1].clone(),
            1 => receipt[1] = crate::state::ObjectReference::Live(alien),
            2 => receipt.push(receipt[1].clone()),
            3 => receipt.clear(),
            _ => unreachable!(),
        }
        cursor.refresh_hash();
        assert!(
            crate::game::entry_exile::validate(&forged, forged.in_flight.as_ref().unwrap())
                .is_err()
        );
        assert!(forged.validate_in_flight().is_err());
        assert!(
            MagicEngine::from_serialization_record(
                forged.pack.clone(),
                forged.serialization_record()
            )
            .is_err()
        );
    }
}
