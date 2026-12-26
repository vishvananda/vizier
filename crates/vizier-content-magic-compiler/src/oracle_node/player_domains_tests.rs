//! Loops over players and sets of players: the printed readings and the near
//! misses that stay refused.
use super::CompilePath;
use vizier_rules::{ActionKind, Operation, ProposalKind};

fn compile(type_line: &str, text: &str) -> Result<crate::CompiledCard, String> {
    let source = super::tests::probe_source(type_line, text);
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = compiler.compile_with_path(&source, &rules);
    if path == CompilePath::Node {
        result.map_err(|error| format!("{error:?}"))
    } else {
        Err(format!("{path:?}: {result:?}"))
    }
}

/// Every operation of a program, with those of its blocks.
fn all(operations: &[Operation]) -> Vec<&Operation> {
    let mut found = Vec::new();
    for operation in operations {
        found.push(operation);
        if let Operation::ForEach { operations, .. } | Operation::Simultaneous { operations, .. } =
            operation
        {
            found.extend(all(operations));
        }
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            found.extend(all(then_operations));
            found.extend(all(else_operations));
        }
    }
    found
}

/// Rule 608.2e: each step is done for all players before the next one.
#[test]
fn every_player_exiles_then_sacrifices_then_returns() {
    for text in [
        "Each player exiles all creature cards from their graveyard, then sacrifices all creatures they control, then puts all cards they exiled this way onto the battlefield.",
        "Each player exiles all artifact cards from their graveyard, then sacrifices all artifacts they control, then puts all cards they exiled this way onto the battlefield.",
    ] {
        let card = compile("Sorcery", text).unwrap_or_else(|error| panic!("{text}: {error}"));
        let program = &card.abilities[0].program;
        let sacrifices = all(&program.operations)
            .into_iter()
            .filter(|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::BatchSacrifice,
                        ..
                    }
                )
            })
            .count();
        assert_eq!(sacrifices, 1, "{program:?}");
    }
}

/// The count is each player's own, and the second operand of the proposal is
/// the player who creates.
#[test]
fn each_player_creates_tokens_for_their_own_count() {
    let card = compile(
        "Sorcery",
        "Each player creates a 1/1 green Cat creature token for each untapped Forest they control.",
    )
    .unwrap();
    let program = &card.abilities[0].program;
    let found = all(&program.operations).into_iter().any(|operation| {
        matches!(operation, Operation::ForEach { item, operations, .. }
        if operations.iter().any(|operation| matches!(operation, Operation::ProposeEvent {
            kind: ProposalKind::CreateToken,
            inputs,
        } if inputs.get(1) == Some(item))))
    });
    assert!(found, "{program:?}");
}

#[test]
fn a_set_of_players_creates_tokens_when_that_is_the_whole_program() {
    let card = compile(
        "Creature",
        "Whenever this creature attacks, each player creates a Treasure token.",
    )
    .unwrap();
    let program = &card.abilities[0].program;
    assert!(
        all(&program.operations).into_iter().any(|operation| {
            matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::CreateToken,
                    ..
                }
            )
        }),
        "{program:?}"
    );
}

/// The tokens of all players enter in one event (rules 111.2 and 608.2f).
#[test]
fn the_tokens_of_all_players_are_one_event_beside_damage() {
    let text = "At the beginning of your upkeep, put two descent counters on this enchantment. Then each player creates X Treasure tokens and this enchantment deals X damage to each player, where X is the number of descent counters on this enchantment.";
    let card = compile("Enchantment", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    let program = &card.abilities[0].program;
    let creates = |operation: &&Operation| {
        matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::CreateToken,
                ..
            }
        )
    };
    let batched = all(&program.operations).into_iter().any(|operation| {
        matches!(operation, Operation::Simultaneous { operations, .. }
            if all(operations).iter().any(creates))
    });
    assert!(batched, "{program:?}");
}

/// Rule 609.3: an opponent can't discard only with an empty hand, so the
/// count is the opponents without a discarded card.
#[test]
fn opponents_who_could_not_discard_are_counted_from_the_discard() {
    for text in [
        "Deathtouch\nWhen this creature enters, each opponent discards a card. For each opponent who can't, you gain 4 life.",
        "When this creature enters, each opponent discards a card. For each opponent who can't, put two +1/+1 counters on this creature.",
    ] {
        let card = compile("Creature", text).unwrap_or_else(|error| panic!("{text}: {error}"));
        let program = &card.abilities.last().expect("triggered ability").program;
        assert!(
            all(&program.operations)
                .into_iter()
                .any(|operation| { matches!(operation, Operation::CheckedSubtract { .. }) }),
            "{program:?}"
        );
    }
}

/// Rules 101.4 and 608.2e: each visit waits for the answer of its player,
/// and what the answers take moves after the loop.
#[test]
fn each_visit_of_a_loop_decides_before_anything_moves() {
    for (type_line, text) in [
        (
            "Creature",
            "When this creature enters, each player may search their library for a basic land card, reveal it, put it into their hand, then shuffle.",
        ),
        (
            "Enchantment",
            "At the beginning of your upkeep, each opponent loses 3 life unless that player sacrifices a nonland permanent or discards a card.",
        ),
    ] {
        let card = compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
        let program = &card.abilities[0].program;
        let visit = program
            .operations
            .iter()
            .find_map(|operation| {
                if let Operation::ForEach { operations, .. } = operation {
                    Some(format!("{operations:?}"))
                } else {
                    None
                }
            })
            .expect("the loop of the decisions");
        assert!(!visit.contains("ZoneMove"), "{text}: {program:?}");
    }
}

/// One chosen permanent of a player who does not control the ability is the
/// same action as several (rules 608.2c and 701.21a).
#[test]
fn a_named_player_chooses_one_permanent_to_sacrifice() {
    for (type_line, text) in [
        (
            "Creature",
            "{2}, {T}: Target opponent sacrifices a creature of their choice.",
        ),
        (
            "Creature",
            "Whenever this creature attacks, defending player sacrifices a creature of their choice.",
        ),
    ] {
        compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}

/// Rules 102.2 to 102.4: your team is you and each player who is not your
/// opponent.
#[test]
fn creatures_of_your_team_are_those_no_opponent_controls() {
    compile(
        "Creature",
        "When this creature enters, creatures your team controls get +1/+1 until end of turn.",
    )
    .unwrap();
}

/// Only the players who pass the test create a token (rule 608.2h).
#[test]
fn each_player_who_passes_a_test_creates_a_token() {
    let card = compile(
        "Sorcery",
        "Each player who controls an artifact or enchantment creates a 2/2 green Bear creature token.",
    )
    .unwrap();
    assert!(
        all(&card.abilities[0].program.operations)
            .iter()
            .any(|operation| matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::CreateToken,
                    ..
                }
            ))
    );
}

/// A refused variant names the part that the engine lacks.
#[test]
fn a_refused_object_loop_or_offer_names_the_engine_gap() {
    {
        let (type_line, text, gap) = (
            "Creature",
            "Whenever another creature you control enters, you may exchange control of target artifact and target creature. Do this only once each turn.",
            "no possibility test of this once-each-turn action",
        );
        let error = compile(type_line, text).expect_err(text);
        assert!(error.contains(gap), "{error}");
    }
}

/// An offer marks the once-each-turn action only as the player takes it, and
/// the body reads the life that the trigger observed.
#[test]
fn a_once_each_turn_offer_reads_the_life_gained() {
    let card = compile(
        "Creature",
        "Whenever you gain life, you may put that many +1/+1 counters on each creature you control. Do this only once each turn.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
    let ability = &card.abilities[0];
    assert_eq!(
        ability.trigger_captures.as_deref(),
        Some(&[crate::TriggerCapture::LifeGained][..])
    );
    let operations = all(&ability.program.operations);
    assert!(operations.iter().any(|operation| matches!(
        operation,
        Operation::Query {
            kind: vizier_rules::QueryKind::AbilityActionUntaken,
            ..
        }
    )));
    assert!(operations.iter().any(|operation| matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::TakeAbilityAction,
            ..
        }
    )));
    assert!(operations.iter().any(|operation| matches!(
        operation,
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs,
        } if ability.program.parameters.contains(&inputs[2])
    )));
}

/// A loop can follow a draw, offer each player an act after a first loop, and
/// count who accepted.
#[test]
fn a_loop_beside_another_instruction_or_offer_lowers() {
    for (type_line, text) in [
        (
            "Creature",
            "{3}{U}{B}: Draw a card. Each opponent exiles the top card of their library.",
        ),
        (
            "Sorcery",
            "Each player creates a Treasure token, then each player may discard a card and draw a card.",
        ),
        (
            "Enchantment",
            "At the beginning of your upkeep, each opponent may create a Treasure token. For each opponent who does, you create a Treasure token.",
        ),
    ] {
        compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}
