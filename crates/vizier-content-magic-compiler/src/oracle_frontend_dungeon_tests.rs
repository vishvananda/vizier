use super::*;
use crate::oracle_node::{CompilePath, NodeAbility};
use crate::{CatalogRulesTextPolicy, OracleGrammarCompiler, ReminderPolicy, RulesTextRenderer};
use vizier_rules::{ActionKind, Capability, Operation, ProgramKind, TopExilePlay};

#[test]
fn printed_dungeons_keep_room_identity_display_and_decisions() {
    let grammar = OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let mut totals = [0; 5];
    for line in crate::compiler_dungeon::BUNDLED_SOURCES
        .lines()
        .chain(include_str!("../../../fixtures/cards/undercity.jsonl").lines())
    {
        let source = serde_json::from_str(line).unwrap();
        let (path, result) = grammar.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Dungeon);
        let card = result.unwrap();
        card.validate_sources().unwrap();
        let rooms = &card.card.dungeon.as_ref().unwrap().rooms;
        assert_eq!(rooms.len(), card.abilities.len());
        for (ordinal, (room, ability)) in rooms.iter().zip(&card.abilities).enumerate() {
            assert_eq!(usize::try_from(ability.ordinal).unwrap(), ordinal);
            assert_eq!(ability.spec.active_zones, [crate::AbilityZone::Command]);
            assert_eq!(
                ability.spec.trigger.as_ref().unwrap().event,
                crate::TriggerEventKind::DungeonRoomEntered(room.id)
            );
            assert!(ability.spec.effects.is_empty(), "{}", room.label);
            assert!(ability.display.is_some());
            let program = &ability.program;
            assert_eq!(program.kind, ProgramKind::TriggerResolution);
            totals[0] += 1;
            if let Some(play) = vizier_rules::top_exile_play(program) {
                assert_eq!(play, TopExilePlay::DuringResolution { count: 2 });
                totals[1] += 1;
            }
            for (total, kind) in totals[2..].iter_mut().zip([
                ActionKind::RevealedDraw,
                ActionKind::RevealCreatureWithCountersAndHexproof,
                ActionKind::PayResourceOrLoseLife,
            ]) {
                if program
                    .required_capabilities
                    .contains(&Capability::CoreAction(kind))
                {
                    *total += 1;
                }
            }
        }
        let expected = card.card.faces[0]
            .oracle_text
            .lines()
            .map(|line| {
                line.split_once(" (Leads to: ")
                    .map_or(line, |(effect, _)| effect)
            })
            .collect::<Vec<_>>()
            .join("\n");
        let linked = crate::compile_catalog(
            &rules,
            vec![card],
            None,
            CatalogRulesTextPolicy::RequireComplete,
        )
        .unwrap();
        let dungeon = linked.catalog.dungeons.values().next().unwrap();
        let report = RulesTextRenderer::new(&linked.catalog, ReminderPolicy::None)
            .render_card(dungeon.card());
        assert_eq!(report.plain_text(&linked.catalog).unwrap(), expected);
    }
    assert_eq!(totals, [30, 1, 1, 1, 3]);
}

fn source(oracle_text: &str) -> serde_json::Value {
    serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-000000000d53",
        "name": "Library Witness",
        "layout": "normal",
        "type_line": "Sorcery",
        "oracle_text": oracle_text,
    })
}

#[test]
fn room_owners_bind_changed_amounts_outside_the_diagram() {
    let grammar = OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    for (text, kind) in [
        (
            "Exile the top three cards of your library. You may play them.",
            ActionKind::ExileTopForPlay,
        ),
        (
            "Draw two cards and reveal them. You may cast one of them without paying its mana cost.",
            ActionKind::RevealedDraw,
        ),
        (
            "Each player loses 3 life unless they discard a card.",
            ActionKind::PayResourceOrLoseLife,
        ),
        (
            "Target creature can't attack until your next turn.",
            ActionKind::CreateRuleEffect,
        ),
    ] {
        let source = serde_json::from_value(source(text)).unwrap();
        let (path, result) = grammar.compile_with_path(&source, &rules);
        assert_eq!(path, CompilePath::Node, "{text}: {result:?}");
        let card = result.unwrap();
        let program = &card.abilities[0].program;
        assert_eq!(program.kind, ProgramKind::Resolution);
        assert!(
            program
                .required_capabilities
                .contains(&Capability::CoreAction(kind))
        );
        match kind {
            ActionKind::ExileTopForPlay => assert_eq!(
                vizier_rules::top_exile_play(program),
                Some(TopExilePlay::DuringResolution { count: 3 })
            ),
            ActionKind::RevealedDraw => assert!(program.operations.iter().any(|op| matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::RevealedDraw,
                    item_bound: 2,
                    continuation_slot: Some(0),
                    ..
                }
            ))),
            ActionKind::PayResourceOrLoseLife => assert!(
                program
                    .operations
                    .iter()
                    .any(|op| matches!(op, Operation::ConstInt { value: 3, .. }))
            ),
            ActionKind::CreateRuleEffect => assert!(program.operations.iter().any(|op| matches!(
                op,
                Operation::ConstDuration {
                    value: vizier_rules::DurationKind::UntilNextTurn {
                        player: vizier_rules::DurationPlayer::EffectController
                    },
                    ..
                }
            ))),
            _ => unreachable!(),
        }
    }
}

fn spell(text: &str) -> ir::Ability {
    let faces = export::scryfall(&[source(text)]).unwrap();
    let mut parsed = OracleGrammarCompiler::shared()
        .unwrap()
        .read(&faces[0])
        .unwrap();
    assert_eq!(parsed.card.abilities.len(), 1);
    parsed.card.abilities.remove(0)
}

#[test]
fn room_receipts_reject_unrelated_draw_move_selection_and_payer() {
    let lower = |ability: &ir::Ability| {
        oracle_node::lower_room(
            3,
            DungeonRoomId(8),
            ability,
            None,
            &mut oracle_node::LinkInputs::default(),
        )
    };
    for (text, producer) in [
        (
            "Exile the top two cards of your library. You may play them.",
            0,
        ),
        (
            "Draw three cards and reveal them. You may cast one of them without paying its mana cost.",
            0,
        ),
        (
            "Discard a card and sacrifice a creature, an artifact, and a land.",
            1,
        ),
        (
            "Reveal the top ten cards of your library. Put a creature card from among them onto the battlefield with three +1/+1 counters on it. It gains hexproof until your next turn. Then shuffle.",
            2,
        ),
    ] {
        let mut ability = spell(text);
        assert!(
            matches!(lower(&ability), Ok(NodeAbility::Triggered(_))),
            "{text}"
        );
        let ir::Ability::Spell { body, .. } = &mut ability else {
            panic!()
        };
        let ir::Instruction::Effect { result, .. } = &mut body.instructions[producer] else {
            panic!()
        };
        result.0 = 71;
        assert!(lower(&ability).is_err(), "{text}");
    }
    let mut ability = spell("Each player loses 2 life unless they discard a card.");
    let ir::Ability::Spell { body, .. } = &mut ability else {
        panic!()
    };
    let ir::Instruction::ForEachPlayer { binding, .. } = &mut body.instructions[0] else {
        panic!()
    };
    binding.0 = 72;
    assert!(lower(&ability).is_err());
    assert!(lower(&ir::Ability::Unique(ir::UniqueAbility::VentureOnlyByName)).is_err());
}
