//! Loops over players, offers in turn order and the near misses that stay
//! refused.
use super::context::Lowering;
use super::tests::probe_source;
use super::{CompilePath, NodeAbility, frame};
use oracle_ir_grammar::model::ir;
use vizier_rules::choice_prefix::{ChoiceBranch, staged_sequence, waiting_positions};
use vizier_rules::{ActionKind, Operation, Program, QueryKind};

fn compile(type_line: &str, text: &str) -> Result<Program, String> {
    let source = probe_source(type_line, text);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Node, "{text}");
    let card = card.map_err(|_| format!("{:?}", compiler.audit_nodes(&source)))?;
    let program = card.abilities.last().expect("an ability").program.clone();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    Ok(program)
}

/// The node compiler reads `text` and refuses it for `gap`.
fn refused(type_line: &str, text: &str, gap: &str) {
    let error = compile(type_line, text).expect_err(text);
    assert!(error.contains(gap), "{text}: {error}");
}

#[test]
fn each_opponent_skips_one_turn_part_in_one_visit() {
    let program = compile(
        "Creature",
        "When this creature enters, each opponent skips their next untap step.",
    )
    .unwrap();
    let [
        _,
        Operation::ForEach {
            item, operations, ..
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        panic!("one loop of the players: {program:?}");
    };
    // The visit skips the step of an opponent and of no other player.
    let [
        Operation::Query {
            out: opponent,
            kind: QueryKind::PlayersAreOpponents,
            inputs,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
    ] = operations.as_slice()
    else {
        panic!("a test and a branch: {program:?}");
    };
    assert_eq!(inputs, &[program.parameters[0], *item], "{program:?}");
    assert_eq!(condition, opponent, "{program:?}");
    assert!(else_operations.is_empty(), "{program:?}");
    let [
        Operation::ConstInt {
            out: phase,
            value: 2,
        },
        Operation::ConstInt {
            out: step,
            value: 1,
        },
        Operation::ApplyAction {
            kind: ActionKind::SkipTurnPart,
            inputs,
            ..
        },
    ] = then_operations.as_slice()
    else {
        panic!("one skip of the untap step: {program:?}");
    };
    assert_eq!(inputs, &[*item, *phase, *step], "{program:?}");
}

/// Each search waits at its own place in the loop, and no card moves before
/// the last one (rules 101.4 and 701.23).
#[test]
fn each_player_searches_in_the_loop_and_the_cards_move_after_it() {
    for (type_line, text) in [
        (
            "Sorcery",
            "Each player searches their library for a basic land card, puts it onto the \
             battlefield, then shuffles.",
        ),
        (
            "Creature",
            "When this creature dies, each player may search their library for up to two basic \
             land cards, put them onto the battlefield, then shuffle.",
        ),
        (
            "Creature",
            "When this creature enters, each opponent may search their library for a basic land \
             card, put it onto the battlefield tapped, then shuffle.",
        ),
        (
            "Creature",
            "When this creature enters, each player may search their library for a basic land \
             card, reveal it, put it into their hand, then shuffle.",
        ),
    ] {
        let program = compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
        assert!(staged_sequence(&program), "{text}: {program:?}");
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
            .expect("the loop of the searches");
        assert!(
            visit.contains("BindLibrarySelection"),
            "{text}: {program:?}"
        );
        assert!(!visit.contains("ZoneMove"), "{text}: {program:?}");
        assert!(!visit.contains("ShuffleLibrary"), "{text}: {program:?}");
    }
}

#[test]
fn a_search_whose_cards_part_ways_stays_refused() {
    for text in [
        "Each opponent may search their library for up to three basic land cards. They each put \
         one of those cards onto the battlefield tapped under your control and the rest onto \
         the battlefield tapped under their control. Then each player who searched their \
         library this way shuffles.",
        "Choose two target players. Each of them searches their library for a card, then \
         shuffles and puts that card on top.",
    ] {
        refused("Sorcery", text, "steps of one player inside a player loop");
    }
}

/// The loop offers the cost and gathers the payer, and what follows from the
/// offer is outside the loop (rules 101.4 and 118.12a).
#[test]
fn an_offer_in_turn_order_stops_at_the_first_payer() {
    for (type_line, text) in [
        (
            "Creature",
            "When this creature enters, any player may sacrifice a land of their choice. If a \
             player does, sacrifice this creature.",
        ),
        (
            "Creature",
            "At the beginning of your upkeep, any opponent may sacrifice a creature of their \
             choice. If no one does, draw a card.",
        ),
        (
            "Creature",
            "When this creature enters, any player may pay 5 life. If a player does, sacrifice \
             this creature.",
        ),
        ("Sorcery", "Unless any player pays {2}, draw three cards."),
    ] {
        let program = compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
        assert!(staged_sequence(&program), "{text}: {program:?}");
        let loops = program
            .operations
            .iter()
            .filter(|operation| matches!(operation, Operation::ForEach { .. }))
            .count();
        assert_eq!(loops, 1, "{text}: {program:?}");
        assert!(
            waiting_positions(&program)
                .expect("positions")
                .iter()
                .any(|position| position
                    .branches
                    .iter()
                    .any(|(_, branch)| *branch == ChoiceBranch::Each)),
            "{text}: {program:?}"
        );
    }
}

/// The consequence has no register for the player who paid. In a triggered
/// ability the grammar binds "that player" to the player of the event, so
/// that reading is refused and not performed. It reads no single discarded
/// card where several players can discard.
#[test]
fn a_consequence_about_the_payer_stays_refused() {
    refused(
        "Creature",
        "When this creature enters, any player may pay 5 life. If a player does, that player \
         draws a card.",
        "the player who paid",
    );
    let source = probe_source(
        "Creature",
        "When this creature enters, any player may discard a card. If a player does, you gain \
         life equal to the discarded card's mana value.",
    );
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (path, card) = compiler.compile_with_path(&source, &rules);
    assert_eq!(path, CompilePath::Unselected);
    assert!(card.is_err());
}

/// Each player pays or chooses in their own visit, and one action after the
/// loop takes what all of them gave up (rules 101.4 and 608.2e).
#[test]
fn what_unpaid_players_give_up_leaves_after_the_loop() {
    for (type_line, text) in [
        (
            "Creature",
            "When this creature enters, each opponent sacrifices a permanent of their choice \
             unless they pay {1}.",
        ),
        (
            "Sorcery",
            "Each opponent sacrifices a creature of their choice unless they discard a card.",
        ),
        (
            "Sorcery",
            "Each opponent loses 3 life unless that player sacrifices a nonland permanent of \
             their choice or discards a card.",
        ),
    ] {
        let program = compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
        assert!(staged_sequence(&program), "{text}: {program:?}");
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
            .expect("the loop of the offers");
        for action in ["BatchSacrifice", "ObjectSetZoneChange", "LifeChange"] {
            assert!(!visit.contains(action), "{text}: {program:?}");
        }
    }
}

/// The loop has no set for other consequences.
#[test]
fn a_consequence_that_cannot_wait_stays_refused() {
    for text in [
        "Each opponent mills two cards unless they discard a card.",
        "Each opponent draws a card unless they discard a card.",
    ] {
        refused("Sorcery", text, "steps of one player inside a player loop");
    }
}

/// The payment of a delayed trigger is required, so its decline is refused
/// while the pool covers it (rule 118.3c).
#[test]
fn a_required_mana_payment_compiles() {
    let text = "Destroy target nonblack creature.\nAt the beginning of your next upkeep, pay \
                {2}{B}. If you don't, you lose the game.";
    compile("Instant", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    // A payment that the payer may refuse is a decision of the later ability.
    refused(
        "Instant",
        "Destroy target nonblack creature.\nAt the beginning of your next upkeep, you may pay \
         {2}{B}. If you don't, you lose the game.",
        "delayed trigger body with a whole-ability decision",
    );
}

/// A payment can read the mana cost of an object (rules 107.3g and 118.6).
#[test]
fn a_payment_of_an_object_s_mana_cost_compiles() {
    let text = "Enchant creature\nEnchanted creature has \"At the beginning of your upkeep, \
                sacrifice this creature unless you pay its mana cost.\"";
    let source = probe_source("Enchantment — Aura", text);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (_, card) = compiler.compile_with_path(&source, &rules);
    assert!(card.is_ok(), "{text}: {:?}", compiler.audit_nodes(&source));
    // The grammar binds "its" here to what the artifact is attached to, which
    // is not the artifact.
    refused(
        "Enchantment — Aura",
        "Enchant artifact\nEnchanted artifact has \"At the beginning of your upkeep, sacrifice \
         this artifact unless you pay its mana cost.\"",
        "mana cost of a target",
    );
}

/// In turn order each player pays any amount, and the instructions that
/// follow read the total (rule 101.4).
#[test]
fn join_forces_reads_the_total_paid() {
    for text in [
        "Join forces — Starting with you, each player may pay any amount of mana. Each player \
         draws X cards, where X is the total amount of mana paid this way.",
        "Join forces — Starting with you, each player may pay any amount of mana. Each player \
         mills X cards, where X is the total amount of mana paid this way.",
    ] {
        let source = probe_source("Sorcery", text);
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (_, card) = compiler.compile_with_path(&source, &rules);
        assert!(card.is_ok(), "{text}: {:?}", compiler.audit_nodes(&source));
    }
}

/// The controller's choice for each player of a loop forms one selection, and
/// a set of players discards their hands at once.
#[test]
fn choices_for_each_player_and_opposing_hands_compile() {
    for text in [
        "Node Probe deals 7 damage to each creature. If this spell was cast from exile, for \
         each opponent, choose an artifact or land that player controls. Destroy the chosen \
         permanents.\nForetell {5}{R}",
        "Each opponent discards their hand.",
    ] {
        let source = probe_source("Sorcery", text);
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (_, card) = compiler.compile_with_path(&source, &rules);
        assert!(card.is_ok(), "{text}: {:?}", compiler.audit_nodes(&source));
    }
}

/// Each player in turn chooses in public, and one instruction takes all the
/// chosen permanents. A player who does not sacrifice loses life instead.
#[test]
fn ordered_choices_and_a_sacrifice_or_life_loss_compile() {
    for (type_line, text) in [
        (
            "Creature — Human Druid",
            "When this creature enters, starting with you, each player may choose an artifact \
             or enchantment you don't control. Destroy each permanent chosen this way.",
        ),
        (
            "Creature — Ogre",
            "At the beginning of your end step, each player loses 4 life unless they sacrifice \
             a nontoken creature of their choice.",
        ),
    ] {
        let source = probe_source(type_line, text);
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let rules = crate::default_ruleset().unwrap();
        let (_, card) = compiler.compile_with_path(&source, &rules);
        assert!(card.is_ok(), "{text}: {:?}", compiler.audit_nodes(&source));
    }
}

/// The payer chooses X up to the bound while paying, and the consequence
/// reads the paid amount (rules 107.3f and 118.12).
#[test]
fn a_bounded_x_payment_compiles() {
    let text = "Whenever you gain life, you may pay {X}, where X is less than or equal to the \
                amount of life you gained. If you do, draw X cards.";
    let source = probe_source("Artifact", text);
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let (_, card) = compiler.compile_with_path(&source, &rules);
    assert!(card.is_ok(), "{text}: {:?}", compiler.audit_nodes(&source));
}

/// "For each creature, its controller sacrifices it unless they pay {2}." The
/// grammar reads this offer only with a payment of life, so the test states
/// the same instructions with a mana cost.
fn mana_offer_for_each_creature() -> Program {
    let controller = serde_json::json!(
        {"kind":"ControllerOf","args":{"kind":"Bound","args":0}}
    );
    let ability: ir::Ability = serde_json::from_value(serde_json::json!({
        "kind":"Spell","args":{"announcement":{"targets":[],"modes":null},"body":{"instructions":[
            {"kind":"ForEachObject","args":{
                "objects":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent",
                    "filter":{"kind":"CardType","args":"Creature"}}},
                "binding":0,
                "body":{"instructions":[
                    {"kind":"Effect","args":{"result":1,"operation":{"kind":"PayCost","args":{
                        "player":controller,"cost":{"parts":[{"Mana":[{"Generic":2}]}]},"optional":true}}}},
                    {"kind":"If","args":{
                        "condition":{"kind":"Not","args":{"kind":"PaymentChosen","args":1}},
                        "then":{"instructions":[{"kind":"Effect","args":{"result":2,"operation":{"kind":"Sacrifice","args":{
                            "players":{"kind":"One","args":controller},
                            "objects":{"kind":"One","args":{"kind":"Bound","args":0}},
                            "choose":null}}}}]},
                        "otherwise":{"instructions":[]}}}
                ]}}}
        ]}}
    }))
    .unwrap();
    let node = frame::lower_ability(&mut Lowering::default(), &ability).unwrap();
    let NodeAbility::Spell(body) = node else {
        panic!("a spell")
    };
    body.program
}

/// Rules 101.4 and 608.2f. Each controller is asked for each object in turn
/// order, and one event after the last answer takes the unpaid objects.
#[test]
fn an_unpaid_object_loop_waits_in_each_visit() {
    let program = mana_offer_for_each_creature();
    assert!(staged_sequence(&program), "{program:?}");
    assert!(
        program.operations.iter().any(|operation| matches!(
            operation,
            Operation::Select {
                selector: vizier_rules::SelectorKind::ObjectsByControllerInTurnOrder,
                ..
            }
        )),
        "{program:?}"
    );
    let positions = waiting_positions(&program).unwrap();
    assert!(!positions.is_empty(), "{program:?}");
    assert!(
        positions
            .iter()
            .all(vizier_rules::choice_prefix::ChoicePosition::in_loop),
        "{positions:?}"
    );
    // The permanents leave after the loop.
    let at = |wanted: fn(&Operation) -> bool| program.operations.iter().position(wanted);
    let visits = at(|operation| matches!(operation, Operation::ForEach { .. }));
    let sacrifice = at(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::BatchSacrifice,
                ..
            }
        )
    });
    assert!(visits.is_some() && visits < sacrifice, "{program:?}");
}

/// Payments of life for several objects are one payment of each player, which
/// no visit of one object makes (rule 608.2f).
#[test]
fn a_payment_of_life_for_each_object_is_refused() {
    let text = "For each creature, its controller sacrifices it unless they pay 2 life.";
    let error = compile("Sorcery", text).expect_err(text);
    assert!(
        error.contains("payment gathered from several players"),
        "{error}"
    );
}

/// Rule 608.2f. The damage for all objects is one event.
#[test]
fn damage_for_each_object_is_one_event() {
    let text =
        "Node Probe deals 2 damage to each creature for each Aura attached to that creature.";
    let program = compile("Sorcery", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    assert!(
        program.operations.iter().any(|operation| matches!(
            operation,
            Operation::Simultaneous { operations, .. }
                if matches!(operations.as_slice(), [Operation::ForEach { .. }])
        )),
        "{program:?}"
    );
}

/// Whether an operation of the program, or one in a block, goes back to the
/// start.
fn repeats(operations: &[Operation]) -> bool {
    operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::RepeatProcess,
                ..
            }
        ) || matches!(operation, Operation::If { then_operations, else_operations, .. }
            if repeats(then_operations) || repeats(else_operations))
    })
}

/// Rule 608.2c. "Repeat this process" goes back to the start of the
/// resolution, which reads the state again, and the program counts the passes.
#[test]
fn a_repeated_process_goes_back_to_the_start() {
    for (type_line, text) in [
        (
            "Artifact",
            "{3}, {T}: Target player mills two cards. If two cards that share a color were \
             milled this way, repeat this process.",
        ),
        (
            "Creature",
            "At the beginning of your upkeep, reveal the top card of your library. If it's a \
             land card, put it into your graveyard and repeat this process.",
        ),
    ] {
        let program = compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"));
        assert!(repeats(&program.operations), "{text}: {program:?}");
        assert!(
            program
                .captures
                .iter()
                .any(|capture| capture.tag == vizier_rules::REPEAT_COUNT_CAPTURE),
            "{text}: {program:?}"
        );
    }
}

/// A wait in a pass of a repeated process has the position of the first pass.
#[test]
fn a_repeated_process_waits_and_is_rebuilt() {
    let text = "When this creature enters, you may put a land card from your hand onto the \
                battlefield tapped. If you do, draw a card and repeat this process.";
    let program = compile("Creature", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    assert!(repeats(&program.operations), "{program:?}");
    assert!(staged_sequence(&program), "{program:?}");
    assert!(
        !waiting_positions(&program).unwrap().is_empty(),
        "{program:?}"
    );
}

/// A coin decides its own repeat, so the general restart does not take it.
#[test]
fn a_repeat_that_a_coin_decides_is_not_a_restart() {
    let text = "{4}, {T}: Flip a coin. If you win the flip, destroy target creature an opponent \
                controls. If you lose the flip, destroy target creature you control unless you \
                pay {3} and repeat this process.";
    let compiled = compile("Artifact", text);
    assert!(
        compiled
            .as_ref()
            .map_or(true, |program| !repeats(&program.operations)),
        "{compiled:?}"
    );
}

fn program_of(type_line: &str, text: &str) -> Program {
    compile(type_line, text).unwrap_or_else(|error| panic!("{text}: {error}"))
}

/// Rules 608.2f and 608.2h. The damage that one instruction deals to each
/// player and to that player's creatures is one event.
#[test]
fn damage_to_each_player_and_their_creatures_is_one_event() {
    let program = program_of(
        "Sorcery",
        "For each player, Node Probe deals damage to that player and each creature that player \
         controls equal to the number of creatures they control.",
    );
    let batches = program
        .operations
        .iter()
        .filter(|operation| matches!(operation, Operation::Simultaneous { .. }))
        .count();
    assert_eq!(batches, 1, "{program:?}");
}

/// Rules 101.4 and 608.2e. All players lose life, then each chooses their own
/// number of cards, and the chosen cards are discarded as one event.
#[test]
fn a_loss_and_a_counted_discard_are_two_events_of_all_players() {
    let program = program_of(
        "Creature",
        "Whenever this creature attacks, each player loses life and discards cards equal to \
         the number of permanents they control but don't own.",
    );
    assert!(staged_sequence(&program), "{program:?}");
    assert!(
        program
            .captures
            .iter()
            .any(|capture| capture.tag == vizier_rules::GATHERED_DISCARDS_CAPTURE),
        "{program:?}"
    );
}

/// Rule 101.4. Each player chooses in turn order, and the counters go on
/// after the last choice.
#[test]
fn counters_on_what_each_player_chose_follow_the_last_choice() {
    let program = program_of(
        "Artifact",
        "When this artifact enters, each player chooses a nonland permanent and puts a doom \
         counter on it.",
    );
    assert!(staged_sequence(&program), "{program:?}");
    assert!(
        program
            .captures
            .iter()
            .any(|capture| capture.tag == vizier_rules::GATHERED_OBJECTS_CAPTURE),
        "{program:?}"
    );
}

/// Rules 608.2e and 608.2h. Each instruction of the loop is one event of all
/// players, and its number is read when it is performed.
#[test]
fn a_loss_a_discard_and_a_sacrifice_follow_one_another() {
    let program = program_of(
        "Sorcery",
        "Each player loses half their life, then discards half the cards in their hand, then \
         sacrifices half the creatures they control of their choice. Round up each time.",
    );
    assert!(staged_sequence(&program), "{program:?}");
    for tag in [
        vizier_rules::GATHERED_DISCARDS_CAPTURE,
        vizier_rules::GATHERED_OBJECTS_CAPTURE,
    ] {
        assert!(
            program.captures.iter().any(|capture| capture.tag == tag),
            "{program:?}"
        );
    }
}

/// Rule 608.2c. Each sacrifice is its own event, so each step gathers its own
/// set.
#[test]
fn two_sacrifice_steps_of_all_players_are_two_events() {
    let program = program_of(
        "Sorcery",
        "Each player loses a third of their life, then sacrifices a third of the creatures they \
         control of their choice, then sacrifices a third of the lands they control of their \
         choice. Round up each time.",
    );
    assert!(staged_sequence(&program), "{program:?}");
    for tag in [
        vizier_rules::GATHERED_OBJECTS_CAPTURE,
        vizier_rules::GATHERED_STEP_CAPTURE,
    ] {
        assert!(
            program.captures.iter().any(|capture| capture.tag == tag),
            "{program:?}"
        );
    }
    let sacrifices = program
        .operations
        .iter()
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
    assert_eq!(sacrifices, 2, "{program:?}");
}

/// Rule 608.2c. The two branches of one ability each gather their own cards
/// and players.
#[test]
fn each_branch_of_a_loss_unless_a_discard_has_its_own_sets() {
    let program = program_of(
        "Enchantment",
        "At the beginning of your upkeep, each opponent loses 3 life unless they discard a card. \
         If you're the monarch, instead each opponent loses 6 life unless they discard two cards.",
    );
    assert!(staged_sequence(&program), "{program:?}");
    for tag in [
        vizier_rules::GATHERED_DISCARDS_CAPTURE,
        vizier_rules::GATHERED_PLAYERS_CAPTURE,
        vizier_rules::GATHERED_STEP_CAPTURE,
    ] {
        assert!(
            program.captures.iter().any(|capture| capture.tag == tag),
            "{program:?}"
        );
    }
}

/// Rule 603.3. A triggered ability has no resource payment program of its
/// own, so each player's payment is the ordinary step of the loop.
#[test]
fn a_triggered_loss_unless_a_discard_is_a_step_of_each_player() {
    let program = program_of(
        "Enchantment",
        "At the beginning of your upkeep, each opponent loses 3 life unless they discard a card.",
    );
    assert!(staged_sequence(&program), "{program:?}");
    assert!(
        program
            .captures
            .iter()
            .any(|capture| capture.tag == vizier_rules::GATHERED_DISCARDS_CAPTURE),
        "{program:?}"
    );
}

/// Rule 608.2f. Each player copies their own tokens, and all copies are one
/// event.
#[test]
fn each_controller_copies_their_own_tokens_in_one_event() {
    let program = program_of(
        "Sorcery",
        "For each creature token on the battlefield, its controller creates a token that's a \
         copy of that creature.",
    );
    let players = program
        .operations
        .iter()
        .filter(|operation| {
            matches!(operation, Operation::ForEach { operations, .. }
                if format!("{operations:?}").contains("CreateTokenCopy"))
        })
        .count();
    assert_eq!(players, 1, "{program:?}");
}

/// Rule 609.3. Who can discard is known before the discard, so the players who
/// did are one gathered set.
#[test]
fn opponents_who_cannot_discard_are_gathered_before_the_discard() {
    let program = program_of(
        "Sorcery",
        "Each player discards a card. Each opponent who can't loses 3 life.",
    );
    let text = format!("{program:?}");
    assert!(text.contains("PlayerInSet"), "{program:?}");
    assert!(
        program
            .captures
            .iter()
            .any(|capture| capture.tag == vizier_rules::GATHERED_PLAYERS_CAPTURE),
        "{program:?}"
    );
}

/// Rules 101.4 and 608.2d. Each player chooses a card with the answer, the
/// cards go at once, and only the players who discarded draw.
#[test]
fn players_who_accept_a_discard_are_those_who_draw() {
    let program = program_of(
        "Creature",
        "When this creature enters, each player may discard a card. Each player who discarded a \
         card this way may search their library for a basic land card, reveal it, put it into \
         their hand, then shuffle.",
    );
    assert!(staged_sequence(&program), "{program:?}");
    assert!(
        format!("{program:?}").contains("PlayerInSet"),
        "{program:?}"
    );
}

/// Rule 608.2c. An exile of all creatures waits only for a draw that reads it
/// next. Otherwise it is an ordinary exile with its own consumer.
#[test]
fn an_exile_of_all_creatures_keeps_its_own_consumer() {
    for text in [
        "Exile each creature you control. Return those cards to the battlefield under their \
         owner's control at the beginning of the next end step.",
        "Exile all creatures. Incubate X, where X is the number of creatures exiled this way.",
    ] {
        compile("Instant", text).unwrap_or_else(|error| panic!("{text}: {error}"));
    }
}

/// The program of a spell with these instructions. The grammar prints no text
/// for some instructions, so their tests state them.
fn spell_of(instructions: &serde_json::Value) -> Program {
    let ability: ir::Ability = serde_json::from_value(serde_json::json!({
        "kind":"Spell","args":{
            "announcement":{"targets":[],"modes":null},
            "body":{"instructions":instructions}
        }
    }))
    .unwrap();
    let node = frame::lower_ability(&mut Lowering::default(), &ability).unwrap();
    let NodeAbility::Spell(body) = node else {
        panic!("a spell")
    };
    vizier_rules::verify(&body.program, &vizier_rules::NativeRegistry::default()).unwrap();
    body.program
}

/// Rule 608.2f. "For each creature, its controller gains 1 life." The life
/// gains of a loop over creatures are one event. The engine test of its work
/// states the same loop.
#[test]
fn a_loop_over_creatures_that_gains_life_lowers() {
    let program = spell_of(&serde_json::json!([
        {"kind":"ForEachObject","args":{
            "objects":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent",
                "filter":{"kind":"CardType","args":"Creature"}}},
            "binding":0,
            "body":{"instructions":[{"kind":"Effect","args":{"result":0,"operation":{
                "kind":"GainLife","args":{
                    "amount":{"kind":"Constant","args":1},
                    "players":{"kind":"One","args":{"kind":"ControllerOf",
                        "args":{"kind":"Bound","args":0}}}}}}}]}}}
    ]));
    assert!(
        program.operations.iter().any(|operation| matches!(
            operation,
            Operation::Simultaneous { operations, .. }
                if matches!(operations.as_slice(), [Operation::ForEach { .. }])
        )),
        "{program:?}"
    );
}

/// Rules 118.12 and 608.2e. Each opponent answers, those who accept act in one
/// event, and a later instruction counts them.
#[test]
fn an_offered_token_is_counted_for_each_player_who_made_one() {
    compile(
        "Artifact",
        "At the beginning of your upkeep, each opponent may create a Treasure token. For each \
         opponent who does, you create a Treasure token.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
}

/// Rule 118.12a. Each opponent who does not sacrifice gives the controller a
/// token.
#[test]
fn a_token_for_each_opponent_who_does_not_sacrifice() {
    compile(
        "Creature — Zombie Wizard",
        "Whenever this creature attacks, for each opponent, you create a 2/2 black Zombie \
         creature token unless that player sacrifices a creature of their choice.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
}

/// Rules 101.4 and 608.2c. The payments are recorded, and the damage asks who
/// did not pay.
#[test]
fn damage_to_each_opponent_who_did_not_give_something_up() {
    compile(
        "Creature — Goblin Warlock",
        "At the beginning of your end step, each opponent may discard a card or sacrifice a \
         permanent of their choice. This creature deals 3 damage to each opponent who didn't.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
}

/// Rules 101.4, 118.12a and 608.2e. Each opponent chooses in turn order, and
/// the discards and the life losses are each one event. The later condition is
/// its own instruction.
#[test]
fn life_loss_unless_a_discard_takes_a_later_instruction() {
    compile(
        "Sorcery",
        "Each opponent loses 2 life unless they discard a card. If you control a Demon or Devil, \
         you gain 2 life.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
}

/// Rules 118.12a and 608.2e. Each player is offered each mana cost, and the
/// damage to those who paid neither is one event.
#[test]
fn damage_to_each_player_who_paid_neither_cost() {
    compile(
        "Enchantment",
        "At the beginning of your upkeep, for each player, this enchantment deals 1 damage to \
         that player unless they pay {B} or {3}.",
    )
    .unwrap_or_else(|error| panic!("{error}"));
}

/// Rules 101.4 and 608.2h. "Each player chooses a creature they control and
/// puts X +1/+1 counters on it, where X is the number of creatures you
/// control. Then each player sacrifices a land of their choice." The counters
/// of all players go on in one event, with a number that is read when that
/// step is performed.
#[test]
fn a_counter_step_of_each_player_takes_a_computed_number_and_later_steps() {
    let creatures_of = |player: serde_json::Value| {
        serde_json::json!({"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},
            "kind":"Permanent","filter":{"kind":"AllOf","args":[
                {"kind":"CardType","args":"Creature"},
                {"kind":"ControlledBy","args":{"kind":"One","args":player}}]}}})
    };
    let yours = creatures_of(serde_json::json!({"kind":"AbilityController"}));
    let theirs = creatures_of(serde_json::json!({"kind":"Bound","args":0}));
    let program = spell_of(&serde_json::json!([
        {"kind":"ForEachPlayer","args":{
            "players":{"kind":"All"},"binding":0,"starting_with":null,"in_chosen_direction":false,
            "body":{"instructions":[{"kind":"Effect","args":{"result":0,"operation":{
                "kind":"PutCounters","args":{"placements":[{
                    "amount":{"kind":"CountObjects","args":yours},
                    "kind":{"PowerToughness":[1,1]},
                    "recipients":{"kind":"Objects","args":theirs},
                    "selection":{"count":{"AsManyAsCan":{"kind":"Constant","args":1}},
                        "player":{"kind":"Bound","args":0}}
                }]}}}}]}}},
        {"kind":"Effect","args":{"result":4_294_967_295_u32,"operation":{"kind":"Sacrifice","args":{
            "players":{"kind":"All"},
            "objects":{"kind":"Zone","args":{"scope":{"Shared":"Battlefield"},"kind":"Permanent",
                "filter":{"kind":"CardType","args":"Land"}}},
            "choose":{"AsManyAsCan":{"kind":"Constant","args":1}}}}}}
    ]));
    assert!(staged_sequence(&program), "{program:?}");
}

/// Rule 608.2g. One offer holds the cards of all opposing graveyards, and it
/// gives at most one play of the cards of each owner.
#[test]
fn a_cast_from_each_opposing_graveyard_is_one_offer() {
    let program = program_of(
        "Sorcery",
        "Each opponent mills three cards, then you may cast a spell from each opponent's \
         graveyard without paying its mana cost. If a spell cast this way would be put into a \
         graveyard, exile it instead.",
    );
    let terms = vizier_rules::OfferTerms {
        lands: false,
        terms: vizier_rules::PlayTerms {
            free: true,
            life: false,
            exiles: true,
            ..vizier_rules::PlayTerms::default()
        },
        copies: 0,
        one_per_owner: true,
        mandatory: false,
        parts: vizier_rules::OfferedParts::NONE,
    };
    assert!(
        program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ConstInt { value, .. } if *value == terms.code()
        )),
        "{program:?}"
    );
    let offers = program
        .operations
        .iter()
        .filter(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::OfferPlays,
                    ..
                }
            )
        })
        .count();
    assert_eq!(offers, 1, "{program:?}");
}

/// Rules 101.4, 119.4 and 608.2. Each player in turn pays life, the process
/// repeats until no one pays, and each player gets their own number of tokens.
#[test]
fn a_repeated_payment_of_life_keeps_an_amount_for_each_player() {
    let program = program_of(
        "Sorcery",
        "Starting with you, each player may pay any amount of life. Repeat this process until no \
         one pays life. Each player creates a 1/1 black Rat creature token for each 1 life they \
         paid this way.",
    );
    assert!(
        program
            .captures
            .iter()
            .any(|capture| capture.tag == vizier_rules::TALLIED_PLAYERS_CAPTURE),
        "{program:?}"
    );
    assert!(staged_sequence(&program), "{program:?}");
}

/// Rules 608.2c and 608.2f. One pass for each target, players and objects
/// together, and each pass reads only the card that it exiled.
#[test]
fn each_target_of_any_kind_takes_its_own_card() {
    let program = program_of(
        "Sorcery",
        "Choose any number of target creatures, planeswalkers, and/or players. For each of them, \
         exile the top card of your library, then Node Probe deals damage equal to that card's \
         mana value to that permanent or player. You may play the exiled cards until the end of \
         your next turn.",
    );
    assert!(
        program.operations.iter().any(|operation| matches!(
            operation,
            Operation::Select {
                selector: vizier_rules::SelectorKind::TargetsByControllerInTurnOrder,
                ..
            }
        )),
        "{program:?}"
    );
}
