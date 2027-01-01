//! Structural verification of counted standing spell rules.

use super::*;
use crate::{
    CONTINUATION_VERSION, Capability, IR_VERSION, NativeRegistry, Operation, Program, QueryKind,
};

fn counted_program() -> Program {
    let source = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let bound = Register::new(2, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: vec![source, controller],
        captures: Vec::new(),
        required_capabilities: [Capability::StateQuery].into(),
        operations: vec![
            Operation::Query {
                out: bound,
                kind: QueryKind::PlayerLifeTotal,
                inputs: vec![controller],
            },
            Operation::ChangeSpell {
                inputs: vec![bound],
                next: Some(NextSpell {
                    predicate: Some(ObjectPredicate::CompareInput {
                        number: ObjectNumber::ManaValue,
                        comparison: IntegerComparison::LessThanOrEqual,
                        input: 0,
                    }),
                    this_turn: false,
                    standing: Some(StandingSpells {
                        players: ProhibitedPlayers::Controller,
                        frequency: SpellFrequency::Every,
                        origin: Some(CastOrigin::Hand),
                        span: StandingSpan::Static,
                    }),
                    origin: None,
                }),
                changes: vec![SpellChange::GrantAbility(SpellAbility::Cascade)],
            },
            Operation::Return,
        ],
    }
}

fn change(program: &mut Program) -> (&mut Vec<Register>, &mut NextSpell, &mut Vec<SpellChange>) {
    let Operation::ChangeSpell {
        inputs,
        next: Some(next),
        changes,
    } = &mut program.operations[1]
    else {
        panic!("expected standing spell change");
    };
    (inputs, next, changes)
}

fn accepted(program: &Program) -> bool {
    crate::verify(program, &NativeRegistry::default()).is_ok()
}

#[test]
fn life_alternative_requires_one_unfiltered_next_spell_this_turn() {
    let player = Register::new(0, ValueType::Player);
    let registers = BTreeMap::from([(0, ValueType::Player)]);
    let next = NextSpell {
        predicate: None,
        this_turn: true,
        standing: None,
        origin: None,
    };
    let changes = [SpellChange::OfferLifeByManaValue];
    let valid = |next: Option<&NextSpell>, changes: &[SpellChange]| {
        verify(
            ProgramKind::Resolution,
            &[player],
            &[player],
            next,
            changes,
            &registers,
        )
        .is_ok()
    };
    assert!(valid(Some(&next), &changes));
    assert!(!valid(None, &changes));
    assert!(!valid(
        Some(&next),
        &[SpellChange::OfferLifeByManaValue, SpellChange::EntersTapped],
    ));
    let mut wrong = next.clone();
    wrong.this_turn = false;
    assert!(!valid(Some(&wrong), &changes));
    let mut wrong = next.clone();
    wrong.origin = Some(CastOrigin::Hand);
    assert!(!valid(Some(&wrong), &changes));
    let mut wrong = next;
    wrong.predicate = Some(ObjectPredicate::Subtype(0));
    assert!(!valid(Some(&wrong), &changes));
}

#[test]
fn counted_standing_cascade_accepts_one_verified_integer_read() {
    let program = counted_program();
    assert!(accepted(&program));

    // The old subtype/source form remains valid and still has no numeric input.
    let mut words = counted_program();
    let source = words.parameters[0];
    let word = Register::new(3, ValueType::Subtype);
    words.parameters = vec![source];
    words.required_capabilities.clear();
    words.operations[0] = Operation::ConstSubtype {
        out: word,
        value: "Wizard".into(),
    };
    let (inputs, next, _) = change(&mut words);
    *inputs = vec![word, source];
    next.predicate = Some(ObjectPredicate::All(vec![
        ObjectPredicate::Subtype(0),
        ObjectPredicate::SameObject(1),
    ]));
    assert!(accepted(&words));
}

#[test]
fn counted_standing_cascade_rejects_other_operands_and_shapes() {
    let original = counted_program();
    let mut invalid = Vec::new();

    let mut p = original.clone();
    change(&mut p).0.clear();
    invalid.push(p);
    let mut p = original.clone();
    change(&mut p).0.push(Register::new(0, ValueType::Object));
    invalid.push(p);
    let mut p = original.clone();
    let word = Register::new(3, ValueType::Subtype);
    change(&mut p).0.push(word);
    p.operations.insert(
        1,
        Operation::ConstSubtype {
            out: word,
            value: "Wizard".into(),
        },
    );
    invalid.push(p);
    let mut p = original.clone();
    change(&mut p).0[0] = Register::new(9, ValueType::Int);
    invalid.push(p);
    let mut p = original.clone();
    change(&mut p).0[0] = Register::new(2, ValueType::Player);
    invalid.push(p);
    let mut p = original.clone();
    change(&mut p).0[0] = Register::new(1, ValueType::Int);
    invalid.push(p);
    let mut p = original.clone();
    p.parameters.swap(0, 1);
    invalid.push(p);
    let mut p = original.clone();
    p.parameters.pop();
    invalid.push(p);

    for predicate in [
        ObjectPredicate::CompareInput {
            number: ObjectNumber::ManaValue,
            comparison: IntegerComparison::LessThanOrEqual,
            input: 1,
        },
        ObjectPredicate::CompareInput {
            number: ObjectNumber::Power,
            comparison: IntegerComparison::LessThanOrEqual,
            input: 0,
        },
        ObjectPredicate::CompareInput {
            number: ObjectNumber::ManaValue,
            comparison: IntegerComparison::LessThan,
            input: 0,
        },
        ObjectPredicate::All(vec![
            ObjectPredicate::CompareInput {
                number: ObjectNumber::ManaValue,
                comparison: IntegerComparison::LessThanOrEqual,
                input: 0,
            },
            ObjectPredicate::Colorless,
        ]),
    ] {
        let mut p = original.clone();
        change(&mut p).1.predicate = Some(predicate);
        invalid.push(p);
    }
    let mut p = original.clone();
    change(&mut p).1.predicate = None;
    invalid.push(p);
    let mut p = original.clone();
    *change(&mut p).2 = vec![SpellChange::GrantAbility(SpellAbility::Storm)];
    invalid.push(p);
    let mut p = original.clone();
    change(&mut p).2.push(SpellChange::CantBeCountered);
    invalid.push(p);
    for player in [ProhibitedPlayers::Opponents, ProhibitedPlayers::EachPlayer] {
        let mut p = original.clone();
        change(&mut p).1.standing.as_mut().unwrap().players = player;
        invalid.push(p);
    }
    for origin in [None, Some(CastOrigin::Exile)] {
        let mut p = original.clone();
        change(&mut p).1.standing.as_mut().unwrap().origin = origin;
        invalid.push(p);
    }
    for frequency in [
        SpellFrequency::FirstEachTurn,
        SpellFrequency::EveryControlled,
    ] {
        let mut p = original.clone();
        change(&mut p).1.standing.as_mut().unwrap().frequency = frequency;
        invalid.push(p);
    }
    let mut p = original.clone();
    change(&mut p).1.origin = Some(CastOrigin::Hand);
    invalid.push(p);
    let mut p = original.clone();
    change(&mut p).1.this_turn = true;
    invalid.push(p);
    let mut p = original.clone();
    change(&mut p).1.standing.as_mut().unwrap().span = StandingSpan::ThisTurn;
    invalid.push(p);
    let mut p = original.clone();
    p.kind = ProgramKind::Resolution;
    invalid.push(p);
    let mut p = original.clone();
    p.required_capabilities.clear();
    invalid.push(p);
    let mut p = original.clone();
    if let Operation::Query { inputs, .. } = &mut p.operations[0] {
        inputs[0] = Register::new(9, ValueType::Player);
    }
    invalid.push(p);

    for program in invalid {
        assert!(!accepted(&program), "unexpectedly verified: {program:?}");
    }
}

#[test]
fn countering_spell_colors_require_a_live_controlled_spell_rule() {
    let player = Register::new(0, ValueType::Player);
    let registers = BTreeMap::from([(player.index, ValueType::Player)]);
    let allowed = |standing, changes: &[SpellChange]| {
        let next = NextSpell {
            predicate: None,
            this_turn: false,
            standing,
            origin: None,
        };
        super::verify(
            ProgramKind::Resolution,
            &[player],
            &[player],
            Some(&next),
            changes,
            &registers,
        )
        .is_ok()
    };
    let rule = StandingSpells {
        players: ProhibitedPlayers::Controller,
        frequency: SpellFrequency::EveryControlled,
        origin: None,
        span: StandingSpan::ThisTurn,
    };
    let change = |colors| SpellChange::CantBeCounteredBySpells { colors };
    for colors in 1..=31 {
        assert!(allowed(Some(rule), &[change(colors)]));
    }
    for colors in [0, 32, 33, 255] {
        assert!(!allowed(Some(rule), &[change(colors)]));
    }
    assert_eq!(change(6).tag(), 12);
    assert!(!change(6).stands());
    assert!(!change(6).applies_as_cast());
    assert!(!allowed(None, &[change(6)]));
    assert!(!allowed(Some(rule), &[change(2), change(4)]));
    assert!(!allowed(
        Some(StandingSpells {
            frequency: SpellFrequency::Every,
            ..rule
        }),
        &[change(6)]
    ));
    assert!(!allowed(
        Some(StandingSpells {
            origin: Some(CastOrigin::Hand),
            ..rule
        }),
        &[change(6)]
    ));
    assert!(allowed(Some(rule), &[SpellChange::CantBeCountered]));
}
