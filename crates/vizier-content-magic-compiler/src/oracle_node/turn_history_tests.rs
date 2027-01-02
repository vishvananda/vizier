//! Reads of the recorded events of this turn and of this game, and their near
//! misses.
use super::CompilePath;
use super::tests::probe_source;
use vizier_rules::{
    HistoryEvent, HistoryMoveQuery, HistoryReduction, HistoryZone, ObjectNumber, Operation,
    PlayerFact, QueryKind,
};

#[derive(Default)]
struct Reads {
    moves: Vec<HistoryMoveQuery>,
    facts: Vec<PlayerFact>,
}

/// One program's registers: integer constants and player fact inputs.
#[derive(Default)]
struct Registers {
    constants: Vec<(u16, i64)>,
    inputs: Vec<u16>,
}

fn collect(operations: &[Operation], reads: &mut Reads, registers: &mut Registers) {
    for operation in operations {
        if let Operation::CountMoves { moves, .. } = operation {
            reads.moves.push(*moves);
        }
        if let Operation::ConstInt { out, value } = operation {
            registers.constants.push((out.index, *value));
        }
        if let Operation::Query {
            kind: QueryKind::PlayerFact,
            inputs,
            ..
        } = operation
        {
            registers
                .inputs
                .extend(inputs.iter().map(|input| input.index));
        }
        if let Operation::If {
            then_operations,
            else_operations,
            ..
        } = operation
        {
            collect(then_operations, reads, registers);
            collect(else_operations, reads, registers);
        }
        if let Operation::ForEach { operations, .. }
        | Operation::Simultaneous { operations, .. }
        | Operation::ProposeZoneMoveThen { operations, .. } = operation
        {
            collect(operations, reads, registers);
        }
    }
}

/// The history reads of the card's programs, or none when it is refused.
fn reads(type_line: &str, text: &str) -> Option<Reads> {
    let rules = crate::default_ruleset().unwrap();
    let grammar = crate::OracleGrammarCompiler::shared().unwrap();
    let (path, result) = grammar.compile_with_path(&probe_source(type_line, text), &rules);
    let card = result.ok()?;
    assert_eq!(path, CompilePath::Node, "{text}");
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    let mut reads = Reads::default();
    for program in &catalog.programs {
        let mut registers = Registers::default();
        collect(&program.operations, &mut reads, &mut registers);
        for fact in PlayerFact::ALL {
            if registers.constants.iter().any(|(register, value)| {
                *value == i64::from(fact.tag()) && registers.inputs.contains(register)
            }) {
                reads.facts.push(fact);
            }
        }
    }
    Some(reads)
}

fn query(event: HistoryEvent, reduction: HistoryReduction) -> HistoryMoveQuery {
    HistoryMoveQuery { event, reduction }
}

fn to_stack(reduction: HistoryReduction) -> HistoryMoveQuery {
    query(
        HistoryEvent::Move {
            from: None,
            to: Some(HistoryZone::Stack),
            except: None,
        },
        reduction,
    )
}

#[test]
fn an_event_an_object_and_a_measure_lower_to_one_read() {
    for (type_line, text, expected) in [
        (
            "Enchantment",
            "At the beginning of your end step, put an invitation counter on this enchantment. If you attacked with two or more creatures this turn, draw a card. Otherwise, create a 1/1 white Human creature token.",
            query(HistoryEvent::Attack, HistoryReduction::Count),
        ),
        (
            "Creature",
            "At the beginning of each end step, if you created a token this turn, draw a card.",
            query(HistoryEvent::Creation, HistoryReduction::Count),
        ),
        (
            "Creature",
            "{T}: This creature deals damage to target creature equal to the damage already dealt to it this turn.",
            query(HistoryEvent::DamageTaken, HistoryReduction::Amount),
        ),
        // A departed creature keeps its identity in the record (rule 608.2h).
        (
            "Creature — Rat",
            "When this creature dies, create X 1/1 black Rat creature tokens, where X is the amount of damage dealt to it this turn.",
            query(HistoryEvent::DamageTaken, HistoryReduction::Amount),
        ),
        (
            "Creature",
            "At the beginning of your end step, draw a card for each card type among spells you've cast this turn.",
            to_stack(HistoryReduction::CardTypes),
        ),
        (
            "Creature",
            "At the beginning of combat on your turn, create an X/X blue and red Elemental creature token with flying and haste, where X is the greatest mana value among instant and sorcery spells you've cast this turn.",
            to_stack(HistoryReduction::Greatest(ObjectNumber::ManaValue)),
        ),
        (
            "Sorcery",
            "Node Probe deals damage to each creature your opponents control equal to the total mana value of other spells you've cast this turn.",
            to_stack(HistoryReduction::Total(ObjectNumber::ManaValue)),
        ),
        (
            "Creature",
            "At the beginning of your end step, if one or more cards were put into exile this turn, draw a card.",
            HistoryMoveQuery::moves(None, Some(HistoryZone::Exile)),
        ),
        (
            "Creature",
            "At the beginning of each end step, if three or more cards were put into your graveyard from anywhere other than the battlefield this turn, draw a card.",
            query(
                HistoryEvent::Move {
                    from: None,
                    to: Some(HistoryZone::Graveyard),
                    except: Some(HistoryZone::Battlefield),
                },
                HistoryReduction::Count,
            ),
        ),
    ] {
        let found = reads(type_line, text).unwrap_or_else(|| panic!("refused: {text}"));
        assert!(found.moves.contains(&expected), "{text}: {:?}", found.moves);
    }
}

#[test]
fn a_player_fact_answers_what_the_player_did() {
    for (text, facts) in [
        (
            "When this creature enters, create a 1/1 white Human Soldier creature token for each time you've cast a commander from the command zone this game.",
            &[PlayerFact::CommanderCasts][..],
        ),
        (
            "At the beginning of your end step, if you didn't play a land this turn, you may draw a card.",
            &[PlayerFact::LandsPlayed],
        ),
        (
            "At the beginning of your end step, if you've scried or surveilled this turn, draw a card.",
            &[PlayerFact::Scries, PlayerFact::Surveils],
        ),
    ] {
        let found = reads("Creature", text).unwrap_or_else(|| panic!("refused: {text}"));
        for fact in facts {
            assert!(found.facts.contains(fact), "{text}: {:?}", found.facts);
        }
    }
}

#[test]
fn a_mana_ability_reads_the_land_plays() {
    let text = "{T}: Add {U}. If you played a land this turn, add {B} instead.";
    let found = reads("Land", text).unwrap_or_else(|| panic!("refused: {text}"));
    assert!(
        found.facts.contains(&PlayerFact::LandsPlayed),
        "{:?}",
        found.facts
    );
}

#[test]
fn a_history_no_record_answers_is_refused() {
    for text in [
        // The record keeps no creature types to tell apart.
        "At the beginning of your end step, draw a card for each creature type among spells you've cast this turn.",
        // Only the turn's facts are kept.
        "At the beginning of your end step, if you attacked with a creature last turn, draw a card.",
        // The land count names no zone.
        "At the beginning of your end step, if you played a land from exile this turn, draw a card.",
        // An attacker has one record a turn.
        "At the beginning of your end step, if this creature attacked three or more times this turn, draw a card.",
        // The read can precede the commit of the earlier instruction.
        "{T}: Destroy target artifact. This creature deals damage to target creature equal to the damage already dealt to it this turn.",
        // The record holds no defending player.
        "At the beginning of your end step, if a creature attacked you this turn, draw a card.",
    ] {
        assert!(reads("Creature", text).is_none(), "lowered: {text}");
    }
}

/// The records of a cast and of a departure from the battlefield keep names
/// (rules 201.2a and 603.10a). The record of an entry keeps none.
#[test]
fn a_named_spell_or_departed_permanent_is_read_from_the_turn() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let lowered = |text| {
        let source = probe_source("Sorcery", text);
        compiler.compile_with_path(&source, &rules).1.is_ok()
    };
    assert!(lowered(
        "If you've cast a spell named Peer Through Depths this turn, draw a card."
    ));
    let cast_again = crate::default_ruleset().unwrap();
    let source = probe_source(
        "Creature",
        "You may cast this card from your graveyard if a creature not named Node Probe died this turn.",
    );
    assert!(compiler.compile_with_path(&source, &cast_again).1.is_ok());
    assert!(!lowered(
        "If a creature named Grizzly Bears entered the battlefield under your control this turn, draw a card."
    ));
}

/// A cast ordinal whose spells take a test that no count holds is read as the
/// place of the cast spell (rule 601.2i). The casts of another player are not
/// counted that way.
#[test]
fn a_first_cast_of_tested_spells_is_the_condition_of_the_cast() {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let lowered = |text| {
        let source = probe_source("Enchantment", text);
        compiler.compile_with_path(&source, &rules).1.is_ok()
    };
    assert!(lowered(
        "Whenever you cast your first outlaw spell each turn, you draw a card."
    ));
    assert!(!lowered(
        "Whenever an opponent casts their first outlaw spell each turn, you draw a card."
    ));
}
