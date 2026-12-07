use vizier_core::{CheckedI64, MatchId};
use vizier_rules::{ActionKind, Capability, Operation, ProposalKind, Register, ValueType};

use super::*;
use crate::CardPack;
use crate::game::{MagicCommand, MagicEngine, MagicOutcome, test_support::Driver};
use crate::state::DecisionValue;

fn pack(count: usize, composed: bool) -> CardPack {
    let source = include_str!("../../../../fixtures/cards/supported-playtest.jsonl")
        .lines()
        .filter(|line| {
            ["Demonic Consultation", "Mountain", "Plains"]
                .iter()
                .any(|name| line.contains(&format!("\"name\":\"{name}\"")))
        })
        .map(|line| {
            if !line.contains("\"name\":\"Demonic Consultation\"") {
                return line.to_owned();
            }
            line.replace(
                "\"name\":\"Demonic Consultation\"",
                "\"name\":\"Generic Consultation\"",
            )
            .replace("\"mana_cost\":\"{B}\"", "\"mana_cost\":\"{0}\"")
        })
        .collect::<Vec<_>>()
        .join("\n");
    let original = CardPack::from_json_lines(&source).unwrap();
    let mut catalog = original.catalog().clone();
    let program = catalog
        .programs
        .iter_mut()
        .find(|program| {
            program.operations.iter().any(|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::ConsultLibraryForNamedCard,
                        ..
                    }
                )
            })
        })
        .unwrap();
    let count_register = program
        .operations
        .iter()
        .find_map(|operation| match operation {
            Operation::ApplyAction {
                kind: ActionKind::ConsultLibraryForNamedCard,
                inputs,
                ..
            } => Some(inputs[2]),
            _ => None,
        })
        .expect("consultation count operand");
    let value = program
        .operations
        .iter_mut()
        .find_map(|operation| match operation {
            Operation::ConstInt { out, value } if *out == count_register => Some(value),
            _ => None,
        })
        .expect("consultation count constant");
    assert_eq!(*value, 6);
    *value = i64::try_from(count).unwrap();
    if composed {
        compose_life_changes(program);
    }
    original.ruleset().verify(program).unwrap();
    let hash = catalog.canonical_hash();
    CardPack::from_compiled_catalog(catalog, original.ruleset().clone(), hash).unwrap()
}

fn compose_life_changes(program: &mut vizier_rules::Program) {
    let player = program.parameters[0];
    let before = Register::new(4, ValueType::Int);
    let after = Register::new(5, ValueType::Int);
    program.operations.splice(
        0..0,
        [
            Operation::ConstInt {
                out: before,
                value: 2,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![player, before],
            },
        ],
    );
    assert_eq!(program.operations.pop(), Some(Operation::Return));
    program.operations.extend([
        Operation::ConstInt {
            out: after,
            value: 3,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs: vec![player, after],
        },
        Operation::Return,
    ]);
    program
        .required_capabilities
        .insert(Capability::LifeChangeProposal);
}

fn board(
    count: usize,
    size: usize,
    hit: Option<usize>,
    composed: bool,
) -> (MagicEngine, ObjectId, CardNameId) {
    let pack = pack(count, composed);
    let mountain = pack.id_for_name("Mountain").unwrap();
    let plains = pack.id_for_name("Plains").unwrap();
    let source = pack.id_for_name("Generic Consultation").unwrap();
    let name = pack
        .catalog()
        .registries
        .card_names
        .id_for("Plains")
        .unwrap();
    let mut deck = vec![mountain; size];
    if let Some(depth) = hit {
        deck[size - depth - 1] = plains;
    }
    deck.push(source);
    let engine = MagicEngine::new_with_opening_hands(
        MatchId([91; 16]),
        [92; 32],
        pack,
        [(PlayerId(1), deck), (PlayerId(2), vec![mountain; 3])],
        1,
    )
    .unwrap();
    let source = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    (engine, source, name)
}

fn resolve(count: usize, size: usize, hit: Option<usize>, composed: bool) -> MagicEngine {
    let (mut engine, source, name) = board(count, size, hit, composed);
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: source },
    );
    for _ in 0..2 {
        driver.pass_holder(&mut engine);
        if engine.pending_value_decision().is_some() {
            break;
        }
    }
    let decision = engine
        .pending_value_decision()
        .expect("name choice during resolution");
    assert_eq!(
        engine.player(PlayerId(1)).unwrap().life,
        CheckedI64::new(if composed { 22 } else { 20 })
    );
    assert!(decision.candidates.contains(&DecisionValue::CardName(name)));
    // Resolution can commit before asking for a value. Answer the retained
    // command at the current boundary, not the driver's next command id.
    let mut answer_meta = driver.meta(&engine, PlayerId(1));
    answer_meta.command_id = engine.pending_command_id().expect("pending resolution");
    let outcome = engine.submit(
        answer_meta,
        MagicCommand::ChooseValue {
            decision_id: decision.id,
            decision_revision: decision.expected_revision,
            value: DecisionValue::CardName(name),
        },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(engine.pending_value_decision().is_none());
    assert_eq!(
        engine.player(PlayerId(1)).unwrap().life,
        CheckedI64::new(if composed { 25 } else { 20 })
    );
    engine
}

#[test]
fn named_consultation_count_controls_the_initial_exile_prefix() {
    for count in [0, 1, 2, 6, 8] {
        for (size, hit) in [(12, Some(7)), (3, Some(0)), (9, None), (0, None)] {
            let engine = resolve(count, size, hit, false);
            let found = hit.filter(|depth| *depth >= count);
            let moved = found.map_or(size, |depth| depth + 1);
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))
                    .len(),
                size - moved
            );
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
                    .len(),
                usize::from(found.is_some())
            );
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Exile, None))
                    .len(),
                moved - usize::from(found.is_some())
            );
            assert_eq!(
                engine
                    .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
                    .len(),
                1
            );
        }
    }
}

#[test]
fn named_consultation_count_composes_between_life_changes() {
    for count in [2, 8] {
        let engine = resolve(count, 12, Some(9), true);
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
                .len(),
            1
        );
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Exile, None))
                .len(),
            9
        );
    }
}

#[test]
fn named_consultation_count_larger_than_addressable_library_exiles_available_cards() {
    let (engine, _, _) = board(6, 12, Some(9), false);
    let query = engine.rules_query();
    let requests = initial_requests(
        query,
        query.location(ZoneKind::Library, Some(PlayerId(1))),
        query.location(ZoneKind::Exile, None),
        u64::MAX,
    );
    assert_eq!(requests.len(), 12);
}

#[test]
fn named_consultation_compatibility_replays_composed_consumers() {
    for count in [2, 8] {
        let engine = resolve(count, 12, Some(9), true);
        assert_eq!(
            MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
                .unwrap(),
            engine.state
        );
    }
}
