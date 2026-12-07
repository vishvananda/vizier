use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Build,
    Strike,
    Reconfigure,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Declare,
    Resolve,
}

const PARTS: &[TurnPart<Phase, Step>] = &[
    TurnPart::new(Phase::Build, None),
    TurnPart::new(Phase::Strike, Some(Step::Declare)),
    TurnPart::new(Phase::Strike, Some(Step::Resolve)),
    TurnPart::new(Phase::Reconfigure, None),
];

const TURN: TurnStructure<Phase, Step> = TurnStructure::new(PARTS);

#[test]
fn parts_are_ordered_and_distinct() {
    assert!(TURN.parts_are_distinct());
    assert_eq!(TURN.parts().len(), 4);
    assert_eq!(TURN.first(), Some(TurnPart::new(Phase::Build, None)));
    assert_eq!(TURN.last(), Some(TurnPart::new(Phase::Reconfigure, None)));
}

#[test]
fn successor_walks_the_turn_and_ends_at_the_last_part() {
    assert_eq!(
        TURN.successor(TurnPart::new(Phase::Build, None)),
        Some(TurnPart::new(Phase::Strike, Some(Step::Declare)))
    );
    assert_eq!(
        TURN.successor(TurnPart::new(Phase::Strike, Some(Step::Resolve))),
        Some(TurnPart::new(Phase::Reconfigure, None))
    );
    assert_eq!(
        TURN.successor(TurnPart::new(Phase::Reconfigure, None)),
        None
    );
    assert_eq!(
        TURN.successor(TurnPart::new(Phase::Build, Some(Step::Declare))),
        None
    );
}

#[test]
fn position_reports_each_part_once() {
    assert_eq!(
        TURN.position(TurnPart::new(Phase::Strike, Some(Step::Resolve))),
        Some(2)
    );
    assert_eq!(
        TURN.position(TurnPart::new(Phase::Reconfigure, Some(Step::Resolve))),
        None
    );
}

#[test]
fn a_repeated_part_is_not_distinct() {
    const REPEATED: &[TurnPart<Phase, Step>] = &[
        TurnPart::new(Phase::Build, None),
        TurnPart::new(Phase::Build, None),
    ];
    assert!(!TurnStructure::new(REPEATED).parts_are_distinct());
}
