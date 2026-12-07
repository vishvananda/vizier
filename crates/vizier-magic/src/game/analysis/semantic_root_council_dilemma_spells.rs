//! Exercise the typed transitions after every public ballot has been cast.
use crate::game::test_support::Driver;
use crate::state::{DecisionValue, ZoneKind};
use crate::{CardPack, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};
use vizier_core::{MatchId, PlayerId};

fn fixture(control: bool) -> (MagicEngine, Driver) {
    let body = if control {
        "Council's dilemma — Starting with you, each player votes for time or money. For each time vote, take an extra turn after this one. For each money vote, choose a permanent owned by the voter and gain control of it. Exile Generic Ballot Host."
    } else {
        "Council's dilemma — Starting with you, each player votes for death or taxes. Each opponent sacrifices a creature of their choice for each death vote and discards a card for each taxes vote."
    };
    let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000001f41","name":"Generic Ballot Host","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":body,"keywords":["Council's dilemma"]});
    let prop = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-000000001f42","name":"Generic Prop","layout":"normal","type_line":"Artifact Creature","oracle_text":"Shroud","power":"2","toughness":"2"});
    let pack = CardPack::from_json_lines(&format!("{source}\n{prop}")).unwrap();
    let spell = pack.id_for_name("Generic Ballot Host").unwrap();
    let prop = pack.id_for_name("Generic Prop").unwrap();
    let mut engine = MagicEngine::new_puzzle(
        MatchId([143; 16]),
        [144; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards: vec![
                PuzzleCard {
                    definition: spell,
                    owner: PlayerId(1),
                    zone: ZoneKind::Hand,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                },
                PuzzleCard {
                    definition: prop,
                    owner: PlayerId(1),
                    zone: ZoneKind::Battlefield,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                },
                PuzzleCard {
                    definition: prop,
                    owner: PlayerId(2),
                    zone: ZoneKind::Battlefield,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                },
                PuzzleCard {
                    definition: prop,
                    owner: PlayerId(2),
                    zone: ZoneKind::Hand,
                    tapped: false,
                    plus_one_counters: 0,
                    attached_to: None,
                },
            ],
        },
    )
    .unwrap();
    let source = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let mut driver = Driver::new();
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: source },
    );
    for _ in 0..4 {
        if engine.pending_value_decision().is_some() {
            break;
        }
        driver.pass_holder(&mut engine);
    }
    (engine, driver)
}
fn answer(engine: &mut MagicEngine, driver: &Driver, actor: PlayerId, command: MagicCommand) {
    let mut meta = driver.meta(engine, actor);
    meta.command_id = engine.pending_command_id().unwrap();
    let outcome = engine.submit(meta, command);
    assert!(
        !matches!(
            outcome,
            MagicOutcome::Faulted(_) | MagicOutcome::Rejected(_)
        ),
        "{outcome:#?}"
    );
}
pub(super) fn spell_payoff_choices_resume_after_completed_ballots() {
    for control in [false, true] {
        let (mut engine, driver) = fixture(control);
        for (actor, option) in [(PlayerId(1), 0), (PlayerId(2), 1)] {
            let decision = engine.pending_value_decision().expect("ballot");
            answer(
                &mut engine,
                &driver,
                actor,
                MagicCommand::ChooseValue {
                    decision_id: decision.id,
                    decision_revision: decision.expected_revision,
                    value: DecisionValue::VoteOption(option),
                },
            );
        }
        let group = engine
            .pending_object_group_decision()
            .unwrap_or_else(|| panic!("object selection: {:#?}", engine.in_flight));
        if control {
            let foreign = engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .iter()
                .copied()
                .find(|object| engine.owner(*object) == Some(PlayerId(1)))
                .unwrap();
            assert!(!group.candidates.contains(&foreign));
            let before = engine.serialization_record();
            let mut meta = driver.meta(&engine, group.player);
            meta.command_id = engine.pending_command_id().unwrap();
            assert!(matches!(
                engine.submit(
                    meta,
                    MagicCommand::ChooseObjectGroup {
                        decision_id: group.id,
                        decision_revision: group.expected_revision,
                        objects: vec![foreign],
                    }
                ),
                MagicOutcome::Rejected(_)
            ));
            assert_eq!(engine.serialization_record(), before);
        }
        let cursor = engine.in_flight.as_ref().unwrap();
        if let Some(crate::state::EvaluationRequest::ObjectSelection(request)) =
            cursor.evaluation.as_ref().and_then(|e| e.requests.front())
        {
            assert_eq!(
                crate::game::resolution_evaluation::object_selection::validate(
                    &engine, cursor, request
                ),
                Ok(()),
                "object selection domain: {cursor:#?}"
            );
        }
        assert_eq!(
            crate::game::resolution_evaluation::validate(&engine, cursor),
            Ok(()),
            "evaluation cursor: {cursor:#?}"
        );
        assert_eq!(engine.validate_in_flight(), Ok(()), "selection cursor");
        MagicEngine::from_serialization_record(
            engine.card_pack().clone(),
            engine.serialization_record(),
        )
        .expect("object selection record round trip");
        let count = usize::try_from(group.minimum).unwrap();
        let selected = group.candidates[..count].to_vec();
        let command = group.choose(selected).unwrap();
        answer(&mut engine, &driver, group.player, command);
        if control {
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Exile, None))
                    .len(),
                1
            );
        } else {
            let decision = engine
                .pending_object_choice_decision()
                .unwrap_or_else(|| panic!("discard choice: {:#?}", engine.in_flight));
            assert_eq!(engine.validate_in_flight(), Ok(()), "discard cursor");
            answer(
                &mut engine,
                &driver,
                decision.player,
                decision.choose(decision.candidates[0]).unwrap(),
            );
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(2))))
                    .len(),
                2
            );
        }
        assert!(engine.pending_object_group_decision().is_none());
    }
}
