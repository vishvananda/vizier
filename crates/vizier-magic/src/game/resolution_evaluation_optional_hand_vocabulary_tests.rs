//! The admission fence rejects unsupported instructions and private reads.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{ReadKind, classify, vocabulary};
use vizier_rules::{
    ActionKind, DecisionKind, ObjectPredicate, Operation, QueryKind, RegionKind, Register,
    SelectorKind, ValueType,
};

#[test]
fn optional_hand_vocabulary_allows_only_the_checked_domains() {
    assert!(vocabulary::query(QueryKind::PlayerHandSize));
    assert!(vocabulary::query(QueryKind::ObjectSetSize));
    assert!(!vocabulary::query(QueryKind::ObjectPower));
    assert!(vocabulary::action(ActionKind::ObjectSelection));
    assert!(!vocabulary::action(ActionKind::AddResource));
    assert!(vocabulary::region(RegionKind::Hand));
    assert!(!vocabulary::region(RegionKind::Library));
    assert!(vocabulary::decision(DecisionKind::Boolean));
    assert!(!vocabulary::decision(DecisionKind::Color));
    assert!(vocabulary::predicate(&ObjectPredicate::Colors(1)));
    assert!(!vocabulary::predicate(&ObjectPredicate::Colorless));
    assert_eq!(
        vocabulary::selector(SelectorKind::BooleanOptions),
        vocabulary::Selection::Boolean
    );
    assert_eq!(
        vocabulary::selector(SelectorKind::ObjectsInRegion),
        vocabulary::Selection::Hand
    );
    assert_eq!(
        vocabulary::selector(SelectorKind::TopLibraryCardsOfPlayers),
        vocabulary::Selection::Refuse
    );
}

#[test]
fn optional_hand_fence_refuses_unreviewed_runtime_operations() {
    let objects = Register::new(0, ValueType::ObjectSet);
    let native = Operation::NativeCall {
        operation_id: 1,
        inputs: vec![],
        output: None,
        item_bound: 1,
    };
    let entering = Operation::SelectEntering {
        out: objects,
        objects,
        predicate: ObjectPredicate::Colors(1),
        inputs: vec![],
        maximum: 1,
        owners_control: false,
    };
    let iteration = Operation::ForEach {
        collection: objects,
        item: Register::new(2, ValueType::Object),
        maximum: 1,
        authority: vizier_rules::IterationAuthority::FiniteCollection,
        operations: vec![],
    };
    let batch = Operation::Simultaneous {
        maximum: 1,
        operations: vec![],
    };
    assert!(matches!(classify(&native), ReadKind::Refuse));
    assert!(matches!(classify(&entering), ReadKind::Refuse));
    assert!(matches!(classify(&batch), ReadKind::Refuse));
    assert!(matches!(classify(&iteration), ReadKind::Refuse));
    assert!(matches!(
        classify(&Operation::ConstBool {
            out: Register::new(1, ValueType::Bool),
            value: true
        }),
        ReadKind::Pure
    ));
}
