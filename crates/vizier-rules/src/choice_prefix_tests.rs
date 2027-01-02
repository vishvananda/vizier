use std::collections::{BTreeMap, BTreeSet};

use super::{
    ChoiceBranch, ChoicePosition, StagedAnswer, StagedChoice, StagedGap, StagedSelection,
    entry_positions, entry_start, staged_choice, staged_entry, staged_gap, staged_sequence,
    waiting_positions,
};
use crate::{
    ActionKind, DecisionKind, IR_VERSION, Operation, Program, ProgramKind, ProposalKind, QueryKind,
    Register, SelectorKind, ValueType,
};

const TARGET: Register = Register::new(0, ValueType::Target);
const PLAYER: Register = Register::new(1, ValueType::Player);
const OWNER: Register = Register::new(2, ValueType::Player);
const COUNT: Register = Register::new(3, ValueType::Int);
const LIFE: Register = Register::new(4, ValueType::Int);

fn program(operations: Vec<Operation>) -> Program {
    Program {
        version: IR_VERSION,
        continuation_version: crate::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![TARGET, PLAYER],
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations,
    }
}

fn validate() -> Operation {
    Operation::ValidateTarget {
        target: TARGET,
        target_spec: 1,
    }
}

fn act(kind: ActionKind, inputs: Vec<Register>, waits: bool) -> Operation {
    Operation::ApplyAction {
        kind,
        inputs,
        continuation_slot: waits.then_some(0),
        item_bound: 1,
    }
}

fn read(out: Register, kind: QueryKind, input: Register) -> Operation {
    Operation::Query {
        out,
        kind,
        inputs: vec![input],
    }
}

fn number(out: Register, value: i64) -> Operation {
    Operation::ConstInt { out, value }
}

fn discard(player: Register) -> Operation {
    act(ActionKind::DiscardChosen, vec![player, COUNT], true)
}

/// "Return it to the battlefield. It's a Zombie in addition to its other
/// types." The effect is a part of the entry, and an earlier effect is not.
#[test]
fn an_entry_begins_at_the_effects_that_the_permanent_has_as_it_enters() {
    let moved = Register::new(5, ValueType::ObjectSet);
    let arrival = || act(ActionKind::EntryContinuousEffect, vec![TARGET], false);
    let zone_move = Operation::ProposeEventWithResult {
        out: moved,
        kind: ProposalKind::ZoneMove,
        inputs: Vec::new(),
    };
    let start = |operations: Vec<Operation>| {
        let program = program(operations);
        let positions = entry_positions(&program).unwrap();
        let start = entry_start(&program, &positions, positions.len() - 1).unwrap();
        let position = positions[start].clone();
        let staged = staged_entry(&program, &position).is_some();
        (position.at, staged)
    };

    // Only reads precede the entry, so the program runs from its start.
    let alone = vec![validate(), arrival(), number(COUNT, 1), zone_move.clone()];
    assert_eq!(start(alone), (1, false));
    let two = vec![validate(), arrival(), arrival(), zone_move.clone()];
    assert_eq!(start(two), (1, false));

    let after_an_effect = vec![
        validate(),
        act(ActionKind::DestroyObject, vec![TARGET, OWNER], false),
        arrival(),
        zone_move.clone(),
    ];
    assert_eq!(start(after_an_effect), (2, true));
    // The effect belongs to the move that follows it, not to a later one.
    let earlier_entry = vec![validate(), arrival(), zone_move.clone(), zone_move];
    assert_eq!(start(earlier_entry), (3, true));
}

/// Destroy a permanent, then the controller discards a card.
#[test]
fn a_rebuild_skips_a_completed_effect_and_repeats_only_the_live_reads() {
    let program = program(vec![
        validate(),
        read(OWNER, QueryKind::Controller, TARGET),
        act(ActionKind::DestroyObject, vec![TARGET, OWNER], false),
        number(COUNT, 1),
        discard(PLAYER),
        Operation::Return,
    ]);
    let staged = staged_choice(&program, &ChoicePosition::root(4)).unwrap();
    assert_eq!(staged.replay, [[3]]);
    assert_eq!(staged.live, BTreeSet::from([PLAYER.index, COUNT.index]));
    assert!(staged.targets.is_empty());
    assert!(staged_sequence(&program));
}

/// The controller of a permanent that the effect destroyed is a value from
/// before the effect, and the state no longer gives it.
#[test]
fn a_value_read_before_an_effect_is_kept_in_the_record() {
    let program = program(vec![
        validate(),
        read(OWNER, QueryKind::Controller, TARGET),
        act(ActionKind::DestroyObject, vec![TARGET, OWNER], false),
        number(COUNT, 1),
        discard(OWNER),
        Operation::Return,
    ]);
    let staged = staged_choice(&program, &ChoicePosition::root(4)).unwrap();
    assert_eq!(staged.kept, [OWNER]);
    assert_eq!(staged.replay, [[3]]);
    assert!(staged_sequence(&program));
}

/// An instruction after the choice also needs its values.
#[test]
fn the_instructions_after_the_choice_keep_their_values() {
    let lose = |amount| Operation::ProposeEvent {
        kind: ProposalKind::LifeChange,
        inputs: vec![PLAYER, amount],
    };
    let mut operations = vec![
        validate(),
        read(LIFE, QueryKind::ObjectPower, TARGET),
        act(ActionKind::DestroyObject, vec![TARGET, PLAYER], false),
        number(COUNT, 1),
        discard(PLAYER),
        lose(LIFE),
        Operation::Return,
    ];
    let before = staged_choice(&program(operations.clone()), &ChoicePosition::root(4)).unwrap();
    assert_eq!(before.kept, [LIFE]);
    assert_eq!(before.replay, [[3]]);
    operations.swap(1, 2);
    let after = program(operations);
    let staged = staged_choice(&after, &ChoicePosition::root(4)).unwrap();
    assert_eq!(staged.replay, [[2, 3]]);
    assert!(staged.kept.is_empty());
    assert_eq!(staged.targets, BTreeSet::from([TARGET.index]));
}

/// The position in a branch proves the condition, so the rebuild does not
/// evaluate a condition that read the state before the effect.
#[test]
fn a_choice_in_a_branch_proves_its_condition() {
    let condition = Register::new(5, ValueType::Bool);
    let conditional = |then_operations, else_operations| {
        program(vec![
            validate(),
            read(condition, QueryKind::ObjectIsTapped, TARGET),
            act(ActionKind::DestroyObject, vec![TARGET, PLAYER], false),
            Operation::If {
                condition,
                then_operations,
                else_operations,
            },
            Operation::Return,
        ])
    };
    let choice = vec![number(COUNT, 1), discard(PLAYER)];
    for (branch, program) in [
        (ChoiceBranch::Then, conditional(choice.clone(), Vec::new())),
        (ChoiceBranch::Else, conditional(Vec::new(), choice.clone())),
    ] {
        let position = ChoicePosition {
            branches: vec![(3, branch)],
            at: 1,
        };
        let staged = staged_choice(&program, &position).unwrap();
        assert_eq!(staged.replay, [vec![], vec![0]]);
        assert_eq!(staged.live, BTreeSet::from([PLAYER.index, COUNT.index]));
        assert!(staged_sequence(&program));
    }
    // The number of the pause tells the two branches apart.
    let other = vec![
        number(LIFE, 2),
        act(ActionKind::DiscardChosen, vec![PLAYER, LIFE], true),
    ];
    assert!(staged_sequence(&conditional(choice, other)));
}

/// One procedure can wait twice. An operand of the first choice can hold its
/// answer, so the second choice must not read that operand.
#[test]
fn a_procedure_can_wait_more_than_once() {
    let twice = |first| {
        program(vec![
            number(LIFE, 1),
            number(COUNT, 1),
            act(ActionKind::DiscardChosen, vec![PLAYER, first], true),
            discard(PLAYER),
            Operation::Return,
        ])
    };
    assert_eq!(staged_choice(&twice(COUNT), &ChoicePosition::root(3)), None);
    let twice = twice(LIFE);
    assert!(staged_choice(&twice, &ChoicePosition::root(3)).is_some());
    assert!(staged_sequence(&twice));
    let nested = program(vec![
        number(COUNT, 1),
        Operation::Simultaneous {
            maximum: 1,
            operations: vec![Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![PLAYER, COUNT],
            }],
        },
        discard(PLAYER),
        Operation::Return,
    ]);
    assert!(!staged_sequence(&nested));
}

/// The state does not hold an answer, so the pause records each answer that a
/// later instruction reads, and no other.
#[test]
fn a_pause_records_the_answers_that_a_later_instruction_reads() {
    let options = Register::new(6, ValueType::DecisionOptionSet);
    let accepted = Register::new(7, ValueType::Bool);
    let ask = |kind, maximum| Operation::Choose {
        out: accepted,
        player: PLAYER,
        options,
        kind,
        continuation_slot: 1,
        maximum,
    };
    let sequence = |choice, later: Vec<Operation>| {
        let mut operations = vec![
            Operation::Select {
                out: options,
                selector: SelectorKind::BooleanOptions,
                inputs: Vec::new(),
                maximum: 2,
            },
            choice,
            number(COUNT, 1),
            discard(PLAYER),
        ];
        operations.extend(later);
        operations.push(Operation::Return);
        program(operations)
    };
    let gain = || {
        vec![Operation::If {
            condition: accepted,
            then_operations: vec![Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![PLAYER, COUNT],
            }],
            else_operations: Vec::new(),
        }]
    };
    let read_later = sequence(ask(DecisionKind::Boolean, 1), gain());
    let staged = staged_choice(&read_later, &ChoicePosition::root(3)).unwrap();
    assert_eq!(
        staged.answers,
        [StagedAnswer {
            register: accepted,
            kind: DecisionKind::Boolean,
        }]
    );
    assert_eq!(staged.replay, [[2]]);
    assert!(staged_sequence(&read_later));
    let unread = sequence(ask(DecisionKind::Boolean, 1), Vec::new());
    let staged = staged_choice(&unread, &ChoicePosition::root(3)).unwrap();
    assert!(staged.answers.is_empty());
    // A list of answers is not one recorded value.
    assert!(!staged_sequence(&sequence(
        ask(DecisionKind::Boolean, 2),
        gain()
    )));
}

/// An answer changes no state, so a read before it is still exact.
#[test]
fn a_read_before_an_answer_is_repeated() {
    let options = Register::new(6, ValueType::DecisionOptionSet);
    let accepted = Register::new(7, ValueType::Bool);
    let sequence = |effect: Vec<Operation>| {
        let mut operations = vec![
            validate(),
            read(LIFE, QueryKind::ObjectPower, TARGET),
            Operation::Select {
                out: options,
                selector: SelectorKind::BooleanOptions,
                inputs: Vec::new(),
                maximum: 2,
            },
            Operation::Choose {
                out: accepted,
                player: PLAYER,
                options,
                kind: DecisionKind::Boolean,
                continuation_slot: 1,
                maximum: 1,
            },
        ];
        operations.extend(effect);
        operations.push(Operation::If {
            condition: accepted,
            then_operations: vec![act(ActionKind::DiscardChosen, vec![PLAYER, LIFE], true)],
            else_operations: Vec::new(),
        });
        operations.push(Operation::Return);
        program(operations)
    };
    assert!(staged_sequence(&sequence(Vec::new())));
    let destroyed = sequence(vec![act(
        ActionKind::DestroyObject,
        vec![TARGET, PLAYER],
        false,
    )]);
    assert!(staged_sequence(&destroyed));
}

/// A later effect takes the captured values, so a rebuild captures them
/// again. A pause that no effect follows needs no capture.
#[test]
fn a_rebuild_repeats_the_captures_of_a_later_effect() {
    let capture = |value| Operation::Capture {
        capture_tag: 1,
        value,
    };
    let sequence = |later| {
        let mut operations = vec![
            validate(),
            read(LIFE, QueryKind::ObjectPower, TARGET),
            capture(LIFE),
            number(COUNT, 1),
            discard(PLAYER),
        ];
        operations.extend(later);
        operations.push(Operation::Return);
        program(operations)
    };
    let pause = ChoicePosition::root(4);
    let last = staged_choice(&sequence(Vec::new()), &pause).unwrap();
    assert!(!last.captures);
    assert_eq!(last.replay, [[3]]);
    let effect = || act(ActionKind::DestroyObject, vec![TARGET, PLAYER], false);
    let followed = staged_choice(&sequence(vec![effect()]), &pause).unwrap();
    assert!(followed.captures);
    assert_eq!(followed.replay, [[1, 2, 3]]);
    // The value is from before a change, so the record holds it and the
    // rebuild captures the recorded value.
    let mut changed = sequence(vec![effect()]);
    changed.operations.insert(
        3,
        act(ActionKind::DestroyObject, vec![TARGET, PLAYER], false),
    );
    let kept = staged_choice(&changed, &ChoicePosition::root(5)).unwrap();
    assert_eq!(kept.kept, [LIFE]);
    assert_eq!(kept.replay, [[2, 4]]);
}

/// A selection gives its objects in a capture. A rebuild does not repeat the
/// selection, so a later pause records the objects.
#[test]
fn a_pause_after_a_selection_records_its_objects() {
    let candidates = Register::new(6, ValueType::ObjectSet);
    let chosen = Register::new(7, ValueType::ObjectSet);
    let sequence = |later| {
        let mut operations = vec![
            number(COUNT, 1),
            number(LIFE, 1),
            Operation::Select {
                out: candidates,
                selector: SelectorKind::ObjectsInRegion,
                inputs: Vec::new(),
                maximum: 8,
            },
            act(
                ActionKind::ObjectSelection,
                vec![PLAYER, candidates, COUNT],
                true,
            ),
            Operation::LoadCapture {
                out: chosen,
                capture_tag: crate::SELECTED_OBJECTS_CAPTURE,
            },
        ];
        operations.extend(later);
        operations.push(Operation::Return);
        program(operations)
    };
    let sacrifice = || act(ActionKind::BatchSacrifice, vec![chosen], false);
    assert!(staged_sequence(&sequence(vec![sacrifice()])));
    let draw = || Operation::ProposeEvent {
        kind: ProposalKind::Draw,
        inputs: vec![PLAYER, LIFE],
    };
    assert!(staged_sequence(&sequence(vec![sacrifice(), draw()])));
    let later = sequence(vec![draw(), sacrifice()]);
    assert!(staged_sequence(&later));
    let staged = staged_choice(&later, &ChoicePosition::root(5)).unwrap();
    assert_eq!(
        staged.selections,
        [StagedSelection {
            register: chosen,
            capture: crate::SELECTED_OBJECTS_CAPTURE,
        }]
    );
    // The record holds the objects only. Nothing selects them again.
    assert_eq!(staged.replay, [[1]]);
}

/// A second selection replaces the capture of the first one, so a pause at
/// it needs no earlier capture. A later read of the first objects takes them
/// from the record.
#[test]
fn a_selection_replaces_the_objects_of_an_earlier_one() {
    let candidates = Register::new(6, ValueType::ObjectSet);
    let chosen = Register::new(7, ValueType::ObjectSet);
    let found = Register::new(8, ValueType::ObjectSet);
    let again = Register::new(9, ValueType::ObjectSet);
    let count = Register::new(10, ValueType::Int);
    let select = |out| Operation::Select {
        out,
        selector: SelectorKind::ObjectsInRegion,
        inputs: Vec::new(),
        maximum: 8,
    };
    let load = |out| Operation::LoadCapture {
        out,
        capture_tag: crate::SELECTED_OBJECTS_CAPTURE,
    };
    let sacrifice = |objects| act(ActionKind::BatchSacrifice, vec![objects], false);
    let sequence = |last| {
        program(vec![
            number(COUNT, 1),
            select(candidates),
            act(
                ActionKind::ObjectSelection,
                vec![PLAYER, candidates, COUNT],
                true,
            ),
            load(chosen),
            sacrifice(chosen),
            number(count, 1),
            select(found),
            act(
                ActionKind::ObjectSelection,
                vec![PLAYER, found, count],
                true,
            ),
            load(again),
            sacrifice(last),
            Operation::Return,
        ])
    };
    let pause = ChoicePosition::root(7);
    let staged = staged_choice(&sequence(again), &pause).unwrap();
    assert!(staged.captures);
    assert_eq!(staged.overwritten[0].tag, crate::SELECTED_OBJECTS_CAPTURE);
    assert!(staged.selections.is_empty());
    let kept = staged_choice(&sequence(chosen), &pause).unwrap();
    assert_eq!(kept.selections.len(), 1);
    assert_eq!(kept.selections[0].register, chosen);
}

/// A block reads a register that an earlier operation of the block does not
/// define, and a definition in a branch does not hold after the branch.
#[test]
fn liveness_follows_blocks() {
    let live = |operations: &[Operation]| {
        crate::register_flow::live_at_start(operations)
            .into_keys()
            .collect::<Vec<_>>()
    };
    let branch = Operation::If {
        condition: Register::new(9, ValueType::Bool),
        then_operations: vec![number(COUNT, 1), discard(PLAYER)],
        else_operations: Vec::new(),
    };
    assert_eq!(live(std::slice::from_ref(&branch)), [PLAYER.index, 9]);
    assert_eq!(
        live(&[branch, discard(PLAYER)]),
        [PLAYER.index, COUNT.index, 9]
    );
    assert_eq!(
        crate::register_flow::live_at_start(&[]),
        BTreeMap::default()
    );
}

/// The record of a finished discard is not a part of the state, so a later
/// pause keeps it in its own record.
#[test]
fn a_pause_keeps_the_record_of_a_finished_discard() {
    let count = Register::new(5, ValueType::Int);
    let read = || Operation::LoadCapture {
        out: count,
        capture_tag: crate::DISCARDED_COUNT_CAPTURE,
    };
    let gain = || Operation::ProposeEvent {
        kind: ProposalKind::LifeChange,
        inputs: vec![PLAYER, count],
    };
    let once = program(vec![
        number(COUNT, 1),
        discard(PLAYER),
        read(),
        gain(),
        Operation::Return,
    ]);
    assert!(staged_choice(&once, &ChoicePosition::root(1)).is_some());
    let proliferate = act(ActionKind::Proliferate, vec![PLAYER], true);
    let after = program(vec![
        number(COUNT, 1),
        discard(PLAYER),
        proliferate,
        read(),
        gain(),
        Operation::Return,
    ]);
    assert!(staged_choice(&after, &ChoicePosition::root(1)).is_some());
    let kept = staged_choice(&after, &ChoicePosition::root(2)).unwrap();
    assert_eq!(
        kept.kept_captures,
        [
            crate::DISCARDED_CARDS_CAPTURE,
            crate::DISCARDED_COUNT_CAPTURE
        ]
    );
    assert!(staged_sequence(&after));
    // A later discard adds to the record, which the pause cannot continue.
    let twice = program(vec![
        number(COUNT, 1),
        discard(PLAYER),
        discard(PLAYER),
        read(),
        gain(),
        Operation::Return,
    ]);
    assert_eq!(staged_choice(&twice, &ChoicePosition::root(2)), None);
}

/// A lone "surveil N" or "look at the top cards, then put them back in any
/// order" is one procedure, and it owns its choice.
#[test]
fn a_look_and_its_choice_are_one_effect() {
    let region = Register::new(5, ValueType::Region);
    let look = act(
        ActionKind::InspectLibraryTop,
        vec![PLAYER, PLAYER, COUNT],
        false,
    );
    let order = act(
        ActionKind::ReorderRegionTop,
        vec![PLAYER, region, COUNT],
        true,
    );
    let surveil = act(
        ActionKind::ReorderRegionTop,
        vec![PLAYER, region, COUNT, region],
        true,
    );
    let gain = act(ActionKind::SetObjectTapped, vec![TARGET], false);
    let sequence = |operations: &[&Operation]| {
        let mut all = vec![
            number(COUNT, 2),
            Operation::ResolveRegion {
                out: region,
                kind: crate::RegionKind::Library,
                owner: Some(PLAYER),
            },
        ];
        all.extend(operations.iter().map(|&operation| operation.clone()));
        all.push(Operation::Return);
        staged_sequence(&program(all))
    };
    assert!(!sequence(&[&look, &surveil]));
    assert!(sequence(&[&gain, &look, &surveil]));
    assert!(!sequence(&[&look, &order]));
    assert!(!sequence(&[&gain, &look, &order]));
}

/// The controller of the one announced target stays known after it leaves,
/// but not after an effect that can give it to another player.
#[test]
fn the_player_of_a_departed_target_is_read_again() {
    let discarding = |kind| {
        program(vec![
            validate(),
            read(OWNER, QueryKind::TargetController, TARGET),
            act(kind, vec![TARGET], false),
            number(COUNT, 1),
            discard(OWNER),
            Operation::Return,
        ])
    };
    let destroyed = discarding(ActionKind::DestroyObject);
    let staged = staged_choice(&destroyed, &ChoicePosition::root(4)).unwrap();
    assert_eq!(staged.replay, [[1, 3]]);
    assert_eq!(staged.targets, BTreeSet::from([TARGET.index]));
    assert!(staged_sequence(&destroyed));
    let taken = discarding(ActionKind::CreateContinuousEffect);
    assert_eq!(staged_choice(&taken, &ChoicePosition::root(4)), None);
}

/// A sacrifice follows the effects before it, so a rebuild skips them.
#[test]
fn a_sacrifice_can_follow_an_effect() {
    let program = program(vec![
        Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs: vec![PLAYER, LIFE],
        },
        number(COUNT, 1),
        act(
            ActionKind::SimultaneousSacrifice,
            vec![PLAYER, COUNT, COUNT, COUNT],
            true,
        ),
        Operation::Return,
    ]);
    let staged = staged_choice(&program, &ChoicePosition::root(2)).unwrap();
    assert_eq!(staged.replay, [[1]]);
    assert!(staged_sequence(&program));
}

/// The encoding of cipher rebuilds its own wait, so after a choice it is a
/// part of a staged sequence (CR 702.99a). Alone it needs no sequence.
#[test]
fn an_encoding_joins_a_sequence_only_after_a_choice() {
    let options = Register::new(6, ValueType::DecisionOptionSet);
    let accepted = Register::new(7, ValueType::Bool);
    let sequence = |action, choice: bool| {
        let mut operations = Vec::new();
        if choice {
            operations.push(Operation::Select {
                out: options,
                selector: SelectorKind::BooleanOptions,
                inputs: Vec::new(),
                maximum: 2,
            });
            operations.push(Operation::Choose {
                out: accepted,
                player: PLAYER,
                options,
                kind: DecisionKind::Boolean,
                continuation_slot: 1,
                maximum: 1,
            });
        }
        operations.push(act(action, Vec::new(), true));
        operations.push(Operation::Return);
        program(operations)
    };
    assert_eq!(staged_gap(&sequence(ActionKind::CipherEncode, true)), None);
    assert_eq!(
        staged_gap(&sequence(ActionKind::CipherEncode, false)),
        Some(StagedGap::Action(ActionKind::CipherEncode))
    );
    assert_eq!(
        staged_gap(&sequence(ActionKind::CipherCastCopy, true)),
        Some(StagedGap::Action(ActionKind::CipherCastCopy))
    );
}

/// The payment's answer is recorded, and the register of its payer stays
/// usable after it (rule 118.12).
#[test]
fn a_payment_records_whether_the_player_paid() {
    const PAID: Register = Register::new(5, ValueType::Bool);
    let program = program(vec![
        Operation::PayCost {
            out: PAID,
            cost: crate::ManaCostOperand {
                mandatory: false,
                of: None,
                less: 0,
                any: false,
                repeated: false,
                symbols: vec![crate::ManaCostSymbol::Generic(1)],
                generic: None,
            },
            payer: PLAYER,
        },
        Operation::If {
            condition: PAID,
            then_operations: vec![number(COUNT, 1), discard(PLAYER)],
            else_operations: Vec::new(),
        },
        Operation::Return,
    ]);
    assert!(staged_sequence(&program));
    let staged = staged_choice(
        &program,
        &ChoicePosition {
            branches: vec![(1, ChoiceBranch::Then)],
            at: 1,
        },
    )
    .unwrap();
    assert_eq!(staged.replay, [vec![], vec![0]]);
    assert!(staged.answers.is_empty());
}

/// A choice of one value writes only its result. A later draw can read the
/// chooser, and the choice keeps each controller (rules 608.2c and 608.2h).
#[test]
fn a_later_wait_follows_the_choice_of_a_departed_controller() {
    let options = Register::new(6, ValueType::DecisionOptionSet);
    let accepted = Register::new(7, ValueType::Bool);
    let program = program(vec![
        validate(),
        read(OWNER, QueryKind::TargetController, TARGET),
        act(ActionKind::CounterStackObject, vec![TARGET], false),
        Operation::Select {
            out: options,
            selector: SelectorKind::BooleanOptions,
            inputs: Vec::new(),
            maximum: 2,
        },
        Operation::Choose {
            out: accepted,
            player: OWNER,
            options,
            kind: DecisionKind::Boolean,
            continuation_slot: 0,
            maximum: 1,
        },
        Operation::If {
            condition: accepted,
            then_operations: vec![
                number(COUNT, 1),
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    inputs: vec![OWNER, COUNT],
                },
            ],
            else_operations: Vec::new(),
        },
        Operation::Return,
    ]);
    assert!(staged_sequence(&program));
    let draw = ChoicePosition {
        branches: vec![(5, ChoiceBranch::Then)],
        at: 1,
    };
    let staged = staged_choice(&program, &draw).unwrap();
    assert_eq!(staged.replay, [vec![1], vec![0]]);
    assert_eq!(staged.targets, BTreeSet::from([TARGET.index]));
    assert!(staged.answers.is_empty());
}

/// A source reference has no validation, so a procedure can wait for it twice.
/// A target that the program validates later is not yet a fact at the pause.
#[test]
fn a_reference_without_validation_needs_none_in_a_rebuild() {
    let explore = || act(ActionKind::Explore, vec![TARGET, PLAYER], true);
    let twice = program(vec![explore(), explore(), Operation::Return]);
    assert!(staged_sequence(&twice));
    let staged = staged_choice(&twice, &ChoicePosition::root(1)).unwrap();
    assert!(staged.targets.is_empty());
    let late = program(vec![explore(), explore(), validate(), Operation::Return]);
    assert_eq!(staged_choice(&late, &ChoicePosition::root(1)), None);
}

/// A count that a filter took from a hand can tell what the hand holds, so
/// the record must not show it to the player who decides. A count of the whole
/// hand is public (rule 402.3).
#[test]
fn a_record_holds_no_filtered_count_of_a_hidden_zone() {
    let hand = Register::new(5, ValueType::Region);
    let cards = Register::new(6, ValueType::ObjectSet);
    let count = |select: Operation| {
        program(vec![
            Operation::ResolveRegion {
                out: hand,
                kind: crate::RegionKind::Hand,
                owner: Some(PLAYER),
            },
            select,
            read(LIFE, QueryKind::ObjectSetSize, cards),
            act(ActionKind::SetObjectTapped, vec![TARGET], false),
            number(COUNT, 1),
            discard(PLAYER),
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![PLAYER, LIFE],
            },
            Operation::Return,
        ])
    };
    let whole = count(Operation::Select {
        out: cards,
        selector: SelectorKind::ObjectsInRegion,
        inputs: vec![hand],
        maximum: 32,
    });
    assert!(staged_sequence(&whole));
    let filtered = count(Operation::SelectMatching {
        out: cards,
        objects: hand,
        predicate: crate::ObjectPredicate::All(Vec::new()),
        inputs: Vec::new(),
        maximum: 32,
    });
    assert!(!staged_sequence(&filtered));
}

/// Rule 608.2: the players of a loop count what each of them had. The total
/// goes in the record only when each player sees everything that feeds it.
mod filtered_totals {
    use super::super::public_total;
    use super::{COUNT, PLAYER, number};
    use crate::{
        ActionKind, IterationAuthority, ObjectPredicate, Operation, ProposalKind, QueryKind,
        RegionKind, Register, SelectorKind, ValueType,
    };

    const REGION: Register = Register::new(20, ValueType::Region);
    const MEMBERS: Register = Register::new(21, ValueType::ObjectSet);
    const PLAYERS: Register = Register::new(22, ValueType::PlayerSet);
    const EACH: Register = Register::new(23, ValueType::Player);
    const FOUND: Register = Register::new(24, ValueType::ObjectSet);
    const SIZE: Register = Register::new(25, ValueType::Int);

    fn region(kind: RegionKind) -> [Operation; 2] {
        [
            Operation::ResolveRegion {
                out: REGION,
                kind,
                owner: None,
            },
            Operation::Select {
                out: MEMBERS,
                selector: SelectorKind::ObjectsInRegion,
                inputs: vec![REGION],
                maximum: 32,
            },
        ]
    }

    fn each_player(operations: Vec<Operation>) -> [Operation; 2] {
        [
            Operation::Select {
                out: PLAYERS,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: Vec::new(),
                maximum: 32,
            },
            Operation::ForEach {
                collection: PLAYERS,
                item: EACH,
                maximum: 32,
                authority: IterationAuthority::FiniteCollection,
                operations,
            },
        ]
    }

    fn add_those_in(objects: Register) -> Vec<Operation> {
        vec![
            Operation::SelectMatching {
                out: FOUND,
                objects,
                predicate: ObjectPredicate::All(Vec::new()),
                inputs: vec![EACH],
                maximum: 32,
            },
            Operation::Query {
                out: SIZE,
                kind: QueryKind::ObjectSetSize,
                inputs: vec![FOUND],
            },
            Operation::CheckedAdd {
                out: COUNT,
                left: COUNT,
                right: SIZE,
            },
        ]
    }

    fn public(operations: &[Operation]) -> bool {
        let before = operations
            .iter()
            .enumerate()
            .map(|(at, operation)| (0, at, operation))
            .collect::<Vec<_>>();
        public_total(&before, COUNT)
    }

    fn count(source: impl IntoIterator<Item = Operation>, objects: Register) -> bool {
        let mut operations = source.into_iter().collect::<Vec<_>>();
        operations.push(number(COUNT, 0));
        operations.extend(each_player(add_those_in(objects)));
        public(&operations)
    }

    #[test]
    fn a_total_over_the_battlefield_or_the_destroyed_permanents_is_public() {
        assert!(count(region(RegionKind::Battlefield), MEMBERS));
        let destroyed = Operation::ProposeEventWithResult {
            out: FOUND_BEFORE,
            kind: ProposalKind::DestroyObjects,
            inputs: vec![MEMBERS],
        };
        let mut source = region(RegionKind::Battlefield).to_vec();
        source.push(destroyed);
        assert!(count(source, FOUND_BEFORE));
    }

    const FOUND_BEFORE: Register = Register::new(26, ValueType::ObjectSet);

    #[test]
    fn a_total_over_a_hidden_zone_or_an_exile_is_not_public() {
        for kind in [RegionKind::Hand, RegionKind::Library, RegionKind::Exile] {
            assert!(!count(region(kind), MEMBERS), "{kind:?}");
        }
    }

    #[test]
    fn a_total_over_a_captured_value_or_an_operand_is_not_public() {
        let captured = Operation::LoadCapture {
            out: MEMBERS,
            capture_tag: 1,
        };
        assert!(!count([captured], MEMBERS));
        assert!(!count([], MEMBERS));
    }

    #[test]
    fn a_total_of_the_cards_that_each_player_drew_is_not_public() {
        let mut body = vec![Operation::ProposeEventWithResult {
            out: MEMBERS,
            kind: ProposalKind::Draw,
            inputs: vec![EACH],
        }];
        body.extend(add_those_in(MEMBERS));
        let mut operations = vec![number(COUNT, 0)];
        operations.extend(each_player(body));
        assert!(!public(&operations));
        // The action that looks gives its result by no register of its own,
        // so the set stays an operand.
        let looked = Operation::ApplyAction {
            kind: ActionKind::Proliferate,
            inputs: vec![PLAYER],
            continuation_slot: None,
            item_bound: 1,
        };
        assert!(!count([looked], MEMBERS));
    }

    #[test]
    fn a_region_that_an_inner_loop_reads_is_not_public() {
        let mut body = region(RegionKind::Hand).to_vec();
        body.extend(add_those_in(MEMBERS));
        let inner = each_player(body).to_vec();
        let mut operations = vec![number(COUNT, 0)];
        operations.extend(each_player(inner));
        assert!(!public(&operations));
    }
}

/// The arrivals of a completed move are in no state that a rebuild reads, so
/// the record keeps them for a later effect.
#[test]
fn a_pause_after_a_move_keeps_its_arrivals_for_a_later_effect() {
    let receipt = Register::new(5, ValueType::ObjectSet);
    let moved = Operation::ProposeEventWithResult {
        out: receipt,
        kind: ProposalKind::ZoneMove,
        inputs: vec![PLAYER],
    };
    let proliferate = || act(ActionKind::Proliferate, vec![PLAYER], true);
    let later = program(vec![
        number(COUNT, 1),
        moved,
        proliferate(),
        proliferate(),
        Operation::Return,
    ]);
    let kept = staged_choice(&later, &ChoicePosition::root(2)).unwrap();
    let arrivals = crate::zone_move_arrivals_capture(receipt).unwrap();
    assert_eq!(kept.kept_captures, [arrivals.tag]);
}

const PLAYERS: Register = Register::new(5, ValueType::PlayerSet);
const ITEM: Register = Register::new(6, ValueType::Player);
const COUNT_OF_VISIT: Register = Register::new(8, ValueType::Int);

fn each_player(operations: Vec<Operation>) -> Operation {
    Operation::ForEach {
        collection: PLAYERS,
        item: ITEM,
        maximum: 2,
        authority: crate::IterationAuthority::FiniteCollection,
        operations,
    }
}

fn loop_program(body: Vec<Operation>) -> Program {
    program(vec![
        Operation::Select {
            out: PLAYERS,
            selector: SelectorKind::PlayersInTurnOrder,
            inputs: Vec::new(),
            maximum: 2,
        },
        number(COUNT, 1),
        each_player(body),
        Operation::Return,
    ])
}

/// Each player discards, then discards again, and each step defines its own
/// count. A rebuild in the second step keeps the players that the loop visits
/// and skips the finished visits.
#[test]
fn a_wait_inside_a_loop_over_players_has_a_position() {
    let step = |count| {
        [
            number(count, 1),
            act(ActionKind::DiscardChosen, vec![ITEM, count], true),
        ]
    };
    let second = Register::new(7, ValueType::Int);
    let program = loop_program([step(COUNT_OF_VISIT), step(second)].concat());
    let positions = waiting_positions(&program).unwrap();
    let at = |at| ChoicePosition {
        branches: vec![(2, ChoiceBranch::Each)],
        at,
    };
    assert_eq!(positions, [at(1), at(3)]);
    assert!(staged_sequence(&program));
    for (position, count) in positions.iter().zip([0, 2]) {
        let staged = staged_choice(&program, position).unwrap();
        assert_eq!(staged.kept, [PLAYERS]);
        assert_eq!(staged.replay, vec![Vec::new(), vec![count]]);
    }
}

/// A discard can put its answer into its count, so two discards of a later
/// visit cannot share a count from outside the loop.
#[test]
fn a_shared_count_of_two_discards_in_a_loop_is_a_choice_operand() {
    let program = loop_program(vec![discard(ITEM), discard(ITEM)]);
    assert_eq!(staged_gap(&program), Some(StagedGap::ChoiceOperand));
}

/// One effect for each player needs no sequence, and a loop inside a loop has
/// no position.
#[test]
fn a_loop_of_one_effect_is_not_a_sequence_and_one_level_has_positions() {
    let one = loop_program(vec![discard(ITEM)]);
    assert_eq!(staged_gap(&one), Some(StagedGap::OneEffect));
    let nested = loop_program(vec![each_player(vec![discard(ITEM), discard(ITEM)])]);
    assert_eq!(staged_gap(&nested), Some(StagedGap::Loop));
}

/// A completed loop locked each affected object for its effect. The record
/// keeps the last locked target for a later effect (rule 611.2c).
#[test]
fn a_pause_after_a_locked_set_keeps_the_target_capture() {
    let objects = Register::new(5, ValueType::ObjectSet);
    let item = Register::new(6, ValueType::Target);
    let lock = Operation::ForEach {
        collection: objects,
        item,
        maximum: 8,
        authority: crate::IterationAuthority::FiniteCollection,
        operations: vec![
            Operation::Capture {
                capture_tag: 0,
                value: item,
            },
            act(ActionKind::CreateContinuousEffect, vec![item], false),
        ],
    };
    let proliferate = || act(ActionKind::Proliferate, vec![PLAYER], true);
    let mut locked = program(vec![
        Operation::Select {
            out: objects,
            selector: SelectorKind::ObjectsInRegion,
            inputs: Vec::new(),
            maximum: 8,
        },
        lock,
        proliferate(),
        proliferate(),
        Operation::Return,
    ]);
    locked.captures = vec![crate::CaptureSpec {
        tag: 0,
        kind: crate::CaptureKind::LockedTarget,
        value_type: ValueType::Target,
    }];
    let staged = staged_choice(&locked, &ChoicePosition::root(2)).unwrap();
    assert_eq!(staged.kept_captures, [0]);
}

/// A draw changes the running total of drawn cards, so the total that was
/// read before the draw cannot be read again (rule 608.2h).
#[test]
fn a_total_read_before_an_effect_is_kept_in_the_record() {
    let before = Register::new(2, ValueType::Int);
    let after = Register::new(3, ValueType::Int);
    let drawn = Register::new(4, ValueType::Int);
    let load = |out| Operation::LoadCapture {
        out,
        capture_tag: crate::PERFORMED_DRAWS_CAPTURE,
    };
    let mut program = program(vec![
        load(before),
        Operation::ProposeEvent {
            kind: ProposalKind::Draw,
            inputs: vec![PLAYER],
        },
        load(after),
        Operation::CheckedSubtract {
            out: drawn,
            left: after,
            right: before,
        },
        act(ActionKind::DiscardChosen, vec![PLAYER, drawn], true),
        Operation::Return,
    ]);
    // A verified program declares each capture that it loads.
    program.captures = vec![crate::CaptureSpec {
        tag: crate::PERFORMED_DRAWS_CAPTURE,
        kind: crate::CaptureKind::ChosenValue,
        value_type: ValueType::Int,
    }];
    let staged = staged_choice(&program, &ChoicePosition::root(4)).unwrap();
    assert_eq!(staged.kept, [before]);
    // The second load runs again, so it needs the total.
    assert_eq!(staged.kept_captures, [crate::PERFORMED_DRAWS_CAPTURE]);
}

/// A total that nothing reads later is not in the record: it can name cards
/// that the player who rebuilds the pause cannot see.
#[test]
fn a_total_is_in_the_record_only_for_a_later_reader() {
    let chosen = Register::new(5, ValueType::ObjectSet);
    let tag = crate::PERFORMED_DEPARTURES_CAPTURE;
    let pause = |later: Vec<Operation>| {
        let mut operations = vec![
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs: vec![PLAYER],
            },
            act(ActionKind::ObjectSelection, vec![PLAYER], true),
        ];
        operations.extend(later);
        operations.push(Operation::Return);
        let mut program = program(operations);
        program.captures = vec![crate::CaptureSpec {
            tag,
            kind: crate::CaptureKind::ChosenValue,
            value_type: ValueType::ObjectSet,
        }];
        staged_choice(&program, &ChoicePosition::root(1))
            .unwrap()
            .kept_captures
    };
    let order = || act(ActionKind::ReorderLibraryObjects, vec![PLAYER], false);
    let load = Operation::LoadCapture {
        out: chosen,
        capture_tag: tag,
    };
    assert!(pause(vec![order()]).is_empty());
    assert_eq!(pause(vec![order(), load]), [tag]);
    // An effect that is created later takes every captured value.
    let effect = act(ActionKind::CreateContinuousEffect, vec![PLAYER], false);
    assert_eq!(pause(vec![effect]), [tag]);
}

/// The pause at the last instruction of a change, a load of its result, and an
/// action that asks about the loaded objects.
fn pause_about(
    change: Operation,
    tag: u16,
    kind: ActionKind,
    change_after_load: bool,
) -> StagedChoice {
    let result = Register::new(5, ValueType::ObjectSet);
    let mut operations = vec![
        change.clone(),
        Operation::LoadCapture {
            out: result,
            capture_tag: tag,
        },
    ];
    operations.extend(change_after_load.then_some(change));
    let pause = ChoicePosition::root(operations.len());
    operations.push(act(kind, vec![PLAYER, result], true));
    operations.push(Operation::Return);
    let mut program = program(operations);
    program.captures = vec![crate::CaptureSpec {
        tag,
        kind: crate::CaptureKind::ChosenValue,
        value_type: ValueType::ObjectSet,
    }];
    staged_choice(&program, &pause).unwrap()
}

/// The rebuild repeats the load but not the change, so the record holds the
/// result although no later instruction reads it (rule 608.2c). Another
/// change after the load writes the capture again. The record then holds the
/// loaded objects and not the capture, which can name other cards.
fn keeps_what_it_loads_again(change: &Operation, tag: u16, kind: ActionKind) {
    let staged = pause_about(change.clone(), tag, kind, false);
    assert!(staged.kept.is_empty(), "{tag}");
    assert_eq!(staged.replay, [vec![1]], "{tag}");
    assert_eq!(staged.kept_captures, [tag]);

    let staged = pause_about(change.clone(), tag, kind, true);
    assert_eq!(staged.kept, [Register::new(5, ValueType::ObjectSet)]);
    assert_eq!(staged.replay, [Vec::<usize>::new()], "{tag}");
    assert!(staged.kept_captures.is_empty(), "{tag}");
}

fn proposes(kind: ProposalKind) -> Operation {
    Operation::ProposeEvent {
        kind,
        inputs: vec![PLAYER],
    }
}

/// "You may put one of those cards ...": the choice reads the moved objects.
#[test]
fn a_selection_among_moved_objects_keeps_the_total_that_it_loads_again() {
    keeps_what_it_loads_again(
        &proposes(ProposalKind::ZoneMove),
        crate::PERFORMED_ARRIVALS_CAPTURE,
        ActionKind::ObjectSelection,
    );
}

/// "You may cast any number of spells from among the exiled cards": the offer
/// names the cards of the total in the same way (rule 608.2g).
#[test]
fn an_offer_of_moved_cards_keeps_the_total_that_it_loads_again() {
    keeps_what_it_loads_again(
        &proposes(ProposalKind::ZoneMove),
        crate::PERFORMED_ARRIVALS_CAPTURE,
        ActionKind::OfferPlays,
    );
}

/// The sacrificed permanents and the discarded cards are not running totals
/// of the events, and a question reads them in the same way: "for each land
/// sacrificed this way, its controller may search".
#[test]
fn a_question_about_lost_objects_keeps_the_set_that_it_loads_again() {
    keeps_what_it_loads_again(
        &act(ActionKind::BatchSacrifice, vec![PLAYER], false),
        crate::SACRIFICED_OBJECTS_CAPTURE,
        ActionKind::ObjectSelection,
    );
    keeps_what_it_loads_again(
        &proposes(ProposalKind::Discard),
        crate::DISCARDED_CARDS_CAPTURE,
        ActionKind::ObjectSelection,
    );
}

/// A loop that only draws pauses at a replaced draw. After a batch of several
/// players the state cannot tell which visit waits, so the pause has a record.
#[test]
fn draws_of_each_player_after_a_batch_are_a_sequence() {
    let visit = |kind, inputs| Operation::ForEach {
        collection: PLAYERS,
        item: ITEM,
        maximum: 4,
        authority: crate::IterationAuthority::FiniteCollection,
        operations: vec![Operation::ProposeEvent { kind, inputs }],
    };
    let batch = Operation::Simultaneous {
        maximum: 4,
        operations: vec![visit(ProposalKind::ZoneMove, vec![ITEM])],
    };
    let draws = visit(ProposalKind::Draw, vec![ITEM, COUNT]);
    let start = vec![
        number(COUNT, 1),
        Operation::Select {
            out: PLAYERS,
            selector: SelectorKind::PlayersInTurnOrder,
            inputs: Vec::new(),
            maximum: 4,
        },
    ];
    let sequence = |later: Vec<Operation>| {
        let operations = [start.clone(), later, vec![Operation::Return]].concat();
        staged_sequence(&program(operations))
    };
    assert!(sequence(vec![batch, draws.clone()]));
    assert!(!sequence(vec![draws]));
}

#[test]
fn a_loop_of_reads_runs_again_but_a_branch_alone_does_not() {
    let one = Operation::ConstInt {
        out: COUNT,
        value: 1,
    };
    let branch = Operation::If {
        condition: Register::new(5, ValueType::Bool),
        then_operations: vec![one.clone()],
        else_operations: Vec::new(),
    };
    let visit = |operations| Operation::ForEach {
        collection: Register::new(6, ValueType::PlayerSet),
        item: PLAYER,
        maximum: 4,
        authority: crate::IterationAuthority::FiniteCollection,
        operations,
    };
    assert!(super::reading_loop(&visit(vec![one, branch.clone()])));
    assert!(!super::reading_loop(&branch));
    assert!(!super::reading_loop(&visit(vec![Operation::Return])));
}

/// A later pass of a repeated process holds the arrivals of the pass before.
/// They are dead only if each pass writes them again before it reads them.
#[test]
fn the_arrivals_of_the_pass_before_are_dead_only_if_no_pass_reads_them() {
    let moved = Register::new(5, ValueType::ObjectSet);
    let loaded = Register::new(6, ValueType::ObjectSet);
    let tag = crate::zone_move_arrivals_capture(moved).unwrap().tag;
    let load = Operation::LoadCapture {
        out: loaded,
        capture_tag: tag,
    };
    let zone_move = Operation::ProposeEventWithResult {
        out: moved,
        kind: ProposalKind::ZoneMove,
        inputs: Vec::new(),
    };
    let start = act(ActionKind::ProcessStart, Vec::new(), false);
    let again = act(ActionKind::RepeatProcess, Vec::new(), false);
    let dead = |operations, at| {
        crate::choice_prefix::visit_captures(&program(operations), &ChoicePosition::root(at))
    };

    let written_first = vec![
        start.clone(),
        discard(PLAYER),
        zone_move.clone(),
        load.clone(),
        again.clone(),
    ];
    assert_eq!(dead(written_first, 1), BTreeSet::from([tag]));

    // The next pass reads what the pass before moved.
    let read_by_the_next_pass = vec![
        start.clone(),
        load.clone(),
        discard(PLAYER),
        zone_move.clone(),
        again,
    ];
    assert_eq!(dead(read_by_the_next_pass, 2), BTreeSet::new());

    // A program that does not repeat keeps each value.
    let once = vec![start, discard(PLAYER), zone_move, load];
    assert_eq!(dead(once, 1), BTreeSet::new());
}

/// An announced distribution must commit before a later read of a counter or
/// characteristic, including a read inside the batch of recipients.
#[test]
fn announced_counter_distribution_precedes_later_number_reads() {
    let distribute = act(ActionKind::DistributeCounters, vec![], false);
    let kind = Register::new(5, ValueType::Int);
    let counter = Operation::Query {
        out: COUNT,
        kind: QueryKind::ObjectCounterCount,
        inputs: vec![TARGET, kind],
    };
    let power = read(COUNT, QueryKind::ObjectPower, TARGET);
    let batch = Operation::Simultaneous {
        maximum: 3,
        operations: vec![counter.clone()],
    };
    for later in [counter.clone(), power, batch] {
        assert!(super::reads_number_after_change(&program(vec![
            distribute.clone(),
            later,
        ])));
    }
    assert!(!super::reads_number_after_change(&program(vec![
        counter.clone(),
        distribute.clone(),
    ])));
    assert!(!super::reads_number_after_change(&program(vec![
        distribute,
        number(COUNT, 3),
    ])));
    assert!(!super::reads_number_after_change(&program(vec![
        act(ActionKind::DiscardChosen, vec![], true),
        counter,
    ])));
}

/// The first answer is a non-targeting object selection. A later counter-kind
/// question must retain that exact answer rather than select a donor again.
#[test]
fn counter_kind_choice_rebuilds_from_the_selected_donor() {
    let region = Register::new(6, ValueType::Region);
    let battlefield = Register::new(7, ValueType::ObjectSet);
    let controlled = Register::new(8, ValueType::ObjectSet);
    let candidates = Register::new(9, ValueType::ObjectSet);
    let chosen = Register::new(10, ValueType::ObjectSet);
    let donor = Register::new(11, ValueType::Object);
    let donor_ref = Register::new(12, ValueType::Target);
    let zero = Register::new(13, ValueType::Int);
    let options = Register::new(14, ValueType::DecisionOptionSet);
    let kind = Register::new(15, ValueType::CounterKind);
    let tag = Register::new(16, ValueType::Int);
    let existing = Register::new(17, ValueType::Int);
    let absent = Register::new(18, ValueType::Bool);
    let bound = crate::MAXIMUM_BOUNDED_ITEMS;
    let program = program(vec![
        validate(),
        Operation::ResolveRegion {
            out: region,
            kind: crate::RegionKind::Battlefield,
            owner: None,
        },
        Operation::Select {
            out: battlefield,
            selector: SelectorKind::ObjectsInRegion,
            inputs: vec![region],
            maximum: bound,
        },
        Operation::Select {
            out: controlled,
            selector: SelectorKind::ObjectsInSetControlledByPlayer,
            inputs: vec![battlefield, PLAYER],
            maximum: bound,
        },
        Operation::SelectMatching {
            out: candidates,
            objects: controlled,
            predicate: crate::ObjectPredicate::HasCounter,
            inputs: Vec::new(),
            maximum: bound,
        },
        number(COUNT, 1),
        Operation::ApplyAction {
            kind: ActionKind::ObjectSelection,
            inputs: vec![PLAYER, candidates, COUNT],
            continuation_slot: Some(0),
            item_bound: bound,
        },
        Operation::LoadCapture {
            out: chosen,
            capture_tag: crate::SELECTED_OBJECTS_CAPTURE,
        },
        read(donor, QueryKind::SoleObject, chosen),
        Operation::AsTarget {
            out: donor_ref,
            input: donor,
        },
        number(zero, 0),
        Operation::Select {
            out: options,
            selector: SelectorKind::CounterKindsToRemove,
            inputs: vec![donor_ref, COUNT, zero],
            maximum: bound,
        },
        Operation::Choose {
            out: kind,
            player: PLAYER,
            options,
            kind: DecisionKind::CounterKind,
            continuation_slot: 1,
            maximum: 1,
        },
        read(tag, QueryKind::CounterKindTag, kind),
        Operation::Query {
            out: existing,
            kind: QueryKind::ObjectCounterCount,
            inputs: vec![TARGET, tag],
        },
        Operation::CompareInt {
            out: absent,
            left: existing,
            right: zero,
            comparison: crate::IntegerComparison::Equal,
        },
        Operation::If {
            condition: absent,
            then_operations: vec![Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![TARGET, tag, COUNT],
            }],
            else_operations: Vec::new(),
        },
        Operation::Return,
    ]);

    assert_eq!(
        waiting_positions(&program),
        Some(vec![ChoicePosition::root(6), ChoicePosition::root(12)])
    );
    assert!(staged_sequence(&program));
    let staged = staged_choice(&program, &ChoicePosition::root(12)).unwrap();
    assert_eq!(
        staged.selections,
        [StagedSelection {
            register: chosen,
            capture: crate::SELECTED_OBJECTS_CAPTURE,
        }]
    );
    assert!(staged.targets.contains(&TARGET.index));
    assert!(staged.replay[0].contains(&8));
    assert!(staged.replay[0].contains(&9));
    assert!(staged.replay[0].contains(&11));
    assert!(!staged.replay[0].contains(&4));
    assert!(!staged.replay[0].contains(&6));

    // A multi-value scalar answer cannot use this single-answer rebuild.
    let mut invalid = program.clone();
    let Operation::Choose { maximum, .. } = &mut invalid.operations[12] else {
        panic!("expected counter-kind choice");
    };
    *maximum = 2;
    assert!(!staged_sequence(&invalid));
}

#[test]
fn a_filtered_walk_needs_a_preceding_shuffle_on_the_same_path() {
    let shuffle = || act(ActionKind::ShuffleLibrary, vec![OWNER], false);
    let walk = || Operation::Select {
        out: Register::new(7, ValueType::ObjectSet),
        selector: SelectorKind::TopObjectsThroughMatch,
        inputs: vec![
            Register::new(5, ValueType::Region),
            Register::new(6, ValueType::ObjectSet),
            COUNT,
        ],
        maximum: 8,
    };
    let branch = |then_operations, else_operations| Operation::If {
        condition: Register::new(8, ValueType::Bool),
        then_operations,
        else_operations,
    };
    let retained = |ops| {
        let mut body = program(ops);
        body.required_capabilities
            .insert(crate::Capability::CoreAction(ActionKind::ShuffleLibrary));
        super::walk_after_shuffle(&body)
    };
    assert!(retained(vec![branch(vec![shuffle(), walk()], vec![])]));
    assert!(retained(vec![branch(vec![shuffle()], vec![]), walk()]));
    assert!(!retained(vec![branch(vec![shuffle()], vec![walk()])]));
    assert!(!retained(vec![walk(), shuffle()]));
    assert!(!retained(vec![
        shuffle(),
        walk(),
        act(ActionKind::MayMoveObject, vec![], true),
    ]));
}
