//! The same typed intervening condition is read at observation and resolution.
use super::test_support::{CARDS, setup_battlefield};
use crate::state::ObjectReference;
use vizier_content_magic::TriggerConditionDefinition;
use vizier_core::{MatchId, PlayerId};

fn assigned_werewolves_transform_on_each_upkeep_using_per_player_counts() {
    const ORACLES: [&str; 8] = [
        "51685f85-06ad-4de2-a7a6-06e6f59a1cbb",
        "7f59252f-3a37-4a22-938c-001f3208bd94",
        "cde622fa-a634-409d-962c-1e4c5ddf9b3b",
        "4418ff27-57c0-4c94-8aee-6151e4f8b0f9",
        "29b22d41-4c6e-46de-8553-983d05f12f0f",
        "27c2bb87-7e50-4a80-b41c-ff0237a3d648",
        "52855f90-19c1-46c9-8eed-88b3c1722bb0",
        "12330f42-0e3f-40e1-86f3-57a34403d143",
    ];
    let sources = [
        include_str!("../../../../fixtures/cards/sets/DKA/candidates.jsonl"),
        include_str!("../../../../fixtures/cards/sets/ISD/candidates.jsonl"),
        include_str!("../../../../fixtures/cards/sets/SOI/candidates.jsonl"),
    ];
    let selected = sources
        .iter()
        .flat_map(|source| source.lines())
        .filter(|line| {
            let card: serde_json::Value = serde_json::from_str(line).unwrap();
            card["oracle_id"]
                .as_str()
                .is_some_and(|id| ORACLES.contains(&id))
        })
        .collect::<Vec<_>>();
    assert_eq!(selected.len(), ORACLES.len());
    let pack =
        crate::CardPack::from_json_lines(&format!("{CARDS}\n{}", selected.join("\n"))).unwrap();
    for oracle in ORACLES {
        let (mut engine, _, mut driver, objects, _) =
            super::test_support::setup_battlefield_with_pack(
                MatchId([92; 16]),
                pack.clone(),
                &[oracle],
                &[],
            );
        let object = objects[0];
        let faces = pack
            .catalog()
            .card(pack.id_for_oracle(oracle).unwrap())
            .unwrap()
            .faces
            .clone();
        let mut face = 0;
        // Both players' upkeeps; a split one each is not two by one player.
        for (step, (a, b, expected)) in [
            (0, 0, 1),
            (1, 1, 1),
            (0, 2, 0),
            (1, 0, 0),
            (0, 0, 1),
            (2, 0, 0),
        ]
        .into_iter()
        .enumerate()
        {
            stage_end_step(&mut engine, 800 + u64::try_from(step).unwrap(), [a, b]);
            for _ in 0..2 {
                assert!(driver.pass_holder(&mut engine).accepted_boundary());
            }
            assert_eq!(
                engine.active_player(),
                Some(if step % 2 == 0 {
                    PlayerId(2)
                } else {
                    PlayerId(1)
                })
            );
            let stack = engine.location(crate::state::ZoneKind::Stack, None);
            assert_eq!(
                engine.objects_in(stack).len(),
                usize::from(expected != face),
                "{oracle}, {a}/{b}"
            );
            if expected != face {
                driver.resolve(&mut engine);
            }
            let representation = engine
                .state
                .objects()
                .get(object)
                .unwrap()
                .representation
                .card_like()
                .unwrap();
            assert_eq!(
                representation.face.face, faces[expected],
                "{oracle}, {a}/{b}"
            );
            face = expected;
        }
        // The final state and all subsequent actions can be restored from the journal.
        driver.checkpoint(&engine);
    }
}

fn stage_end_step(engine: &mut super::MagicEngine, command: u64, counts: [i64; 2]) {
    let before = engine.active_flow().turn.clone();
    let mut after = before.clone();
    after.phase = crate::state::PhaseKind::Ending;
    after.step = Some(crate::state::StepKind::End);
    let player = engine.active_player().unwrap();
    let meta = super::MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: vizier_core::ClientCommandId(command),
        actor: vizier_core::ActorId(u64::from(player.0)),
        player,
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::System,
    };
    let mut events = Vec::new();
    for (player, count) in [(PlayerId(1), counts[0]), (PlayerId(2), counts[1])] {
        let before = engine.active_game().players[&player].turn_usage.clone();
        let mut after = before.clone();
        after.spells_cast = count.into();
        events.push(crate::state::MagicEventKind::TurnUsageChanged {
            game: engine.state.root_game,
            player,
            before,
            after,
        });
    }
    events.push(crate::state::MagicEventKind::TurnChanged {
        game: engine.state.root_game,
        flow: engine.active_flow_id(),
        before,
        after,
    });
    assert!(
        engine
            .commit(
                meta,
                crate::state::RulesSource::Rule(crate::state::RuleTag(730)),
                events
            )
            .accepted_boundary()
    );
}

pub(super) fn previous_turn_conditions_count_each_player_and_ignore_current_turn() {
    assigned_werewolves_transform_on_each_upkeep_using_per_player_counts();
    let source = include_str!("../../../../fixtures/cards/foundation-upkeep-transform.jsonl");
    let (mut engine, _, _, objects, _) = setup_battlefield(
        MatchId([87; 16]),
        &format!("{CARDS}\n{source}"),
        &["00000000-0000-4000-8000-00000000f421"],
        &[],
    );
    let object = objects[0];
    let definition = engine
        .pack
        .catalog()
        .cards
        .iter()
        .find(|card| {
            engine
                .pack
                .catalog()
                .face(card.faces[0])
                .is_some_and(|face| {
                    face.abilities.iter().any(|id| {
                        engine
                            .pack
                            .catalog()
                            .ability(*id)
                            .unwrap()
                            .trigger
                            .as_ref()
                            .is_some_and(|trigger| {
                                trigger.intervening_condition
                                    == Some(TriggerConditionDefinition::NoSpellsCastLastTurn)
                            })
                    })
                })
        })
        .unwrap();
    let abilities = definition
        .faces
        .iter()
        .map(|face| {
            let face = engine.pack.catalog().face(*face).unwrap();
            engine
                .pack
                .catalog()
                .ability(face.abilities[0])
                .unwrap()
                .clone()
        })
        .collect::<Vec<_>>();
    for (a, b) in [(0, 0), (1, 0), (0, 1), (1, 1), (2, 0), (0, 2), (3, 1)] {
        let root = engine.state.root_game;
        for (player, count) in [(PlayerId(1), a), (PlayerId(2), b)] {
            let usage = &mut engine
                .state
                .instances
                .get_mut(root)
                .unwrap()
                .players
                .get_mut(&player)
                .unwrap()
                .turn_usage;
            usage.previous_turn_spells_cast = count.into();
            // Current-turn spells cannot decide either last-turn condition.
            usage.spells_cast = 7.into();
        }
        for (ability, expected) in abilities.iter().zip([a == 0 && b == 0, a >= 2 || b >= 2]) {
            let query = engine.rules_query();
            assert_eq!(
                super::trigger_condition::boundary_holds(
                    query,
                    &ObjectReference::Live(object),
                    PlayerId(1),
                    ability
                )
                .unwrap(),
                expected
            );
        }
    }
}
