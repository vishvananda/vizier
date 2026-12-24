use vizier_rules::{Operation, SelectorKind};

use crate::{
    AbilityTrait, CoverageStatus, ManaColor, PermanentType, ReminderPolicy, RulesTextRenderer,
    build_catalog, compile_json_line, default_ruleset, ruleset_for_cards,
};

fn compile(source: &str) -> crate::CompiledCard {
    let ruleset = default_ruleset().expect("ruleset");
    compile_json_line(source, &ruleset).expect("DRK capability card")
}

fn assert_rendered(source: &str, expected: &str) {
    let card = compile(source);
    assert_eq!(card.coverage.status, CoverageStatus::Parsed);
    assert!(card.abilities.iter().all(|ability| {
        !ability
            .program
            .operations
            .iter()
            .any(|operation| matches!(operation, Operation::NativeCall { .. }))
    }));
    let base_ruleset = default_ruleset().expect("ruleset");
    let card_ruleset =
        ruleset_for_cards(&base_ruleset, std::slice::from_ref(&card)).expect("card ruleset");
    let catalog = build_catalog(vec![card], &card_ruleset).expect("card catalog");
    let report =
        RulesTextRenderer::new(&catalog, ReminderPolicy::None).render_card(catalog.cards[0].id);
    assert!(report.is_complete(), "{:?}", report.errors);
    assert_eq!(report.plain_text(&catalog).expect("rules text"), expected);
}

pub(crate) fn drk_temporary_object_sets_preserve_global_and_nonwhite_scope() {
    let holy_light = compile(
        r#"{"oracle_id":"8f7dd328-b367-4546-ba79-1efc1e97f2ab","name":"Holy Light","layout":"normal","mana_cost":"{2}{W}","type_line":"Instant","oracle_text":"Nonwhite creatures get -1/-1 until end of turn."}"#,
    );
    // Node lowering selects the set by the object predicate and changes
    // each member it locked in as the spell resolved.
    let creature = vizier_rules::ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit());
    let mut white = vizier_content_magic::ColorSet::default();
    white.insert(ManaColor::White);
    assert_eq!(
        selected_set(&holy_light),
        vizier_rules::ObjectPredicate::All(vec![
            creature.clone(),
            vizier_rules::ObjectPredicate::Not(Box::new(vizier_rules::ObjectPredicate::Colors(
                white.bits()
            ))),
        ])
    );
    assert_eq!(set_change(&holy_light), [-1, -1]);

    let marsh_gas = compile(
        r#"{"oracle_id":"08ae9f91-48c8-4721-a82d-063defc1b727","name":"Marsh Gas","layout":"normal","mana_cost":"{B}","type_line":"Instant","oracle_text":"All creatures get -2/-0 until end of turn."}"#,
    );
    assert_eq!(selected_set(&marsh_gas), creature);
    assert_eq!(set_change(&marsh_gas), [-2, 0]);

    assert_rendered(
        r#"{"oracle_id":"8f7dd328-b367-4546-ba79-1efc1e97f2ab","name":"Holy Light","layout":"normal","mana_cost":"{2}{W}","type_line":"Instant","oracle_text":"Nonwhite creatures get -1/-1 until end of turn."}"#,
        "Nonwhite creatures get -1/-1 until end of turn.",
    );
    assert_rendered(
        r#"{"oracle_id":"08ae9f91-48c8-4721-a82d-063defc1b727","name":"Marsh Gas","layout":"normal","mana_cost":"{B}","type_line":"Instant","oracle_text":"All creatures get -2/-0 until end of turn."}"#,
        "All creatures get -2/-0 until end of turn.",
    );
}

pub(crate) fn drk_tap_spells_preserve_global_color_and_chosen_x_targets() {
    let ruleset = default_ruleset().expect("ruleset");
    let riptide = compile(
        r#"{"oracle_id":"b4541f38-23c1-4f51-a35b-0b222cdaed2c","name":"Riptide","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"Tap all blue creatures."}"#,
    );
    let mut blue = vizier_content_magic::ColorSet::default();
    blue.insert(ManaColor::Blue);
    assert_eq!(
        selected_set(&riptide),
        vizier_rules::ObjectPredicate::All(vec![
            vizier_rules::ObjectPredicate::Colors(blue.bits()),
            vizier_rules::ObjectPredicate::CardTypes(PermanentType::Creature.runtime_bit()),
        ])
    );

    let source = r#"{"oracle_id":"8bbc9f21-2b4d-4d03-aef1-f5bf0b79257c","name":"Word of Binding","layout":"normal","mana_cost":"{X}{B}{B}","type_line":"Sorcery","oracle_text":"Tap X target creatures."}"#;
    let word = compile(source);
    let [target] = word.abilities[0].spec.targets.as_slice() else {
        panic!("one target group")
    };
    assert_eq!(
        target.count_binding,
        crate::TargetCountBinding::ExactlyChosenX
    );
    assert_eq!(
        (target.minimum, target.maximum),
        (0, vizier_rules::MAXIMUM_BOUNDED_ITEMS)
    );
    assert!(target.distinct);
    assert!(
        word.abilities[0]
            .program
            .operations
            .iter()
            .any(|operation| {
                matches!(
                    operation,
                    Operation::Select {
                        selector: SelectorKind::LegalTargets,
                        ..
                    }
                )
            })
    );

    assert_rendered(
        r#"{"oracle_id":"b4541f38-23c1-4f51-a35b-0b222cdaed2c","name":"Riptide","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"Tap all blue creatures."}"#,
        "Tap all blue creatures.",
    );
    assert_rendered(
        r#"{"oracle_id":"8bbc9f21-2b4d-4d03-aef1-f5bf0b79257c","name":"Word of Binding","layout":"normal","mana_cost":"{X}{B}{B}","type_line":"Sorcery","oracle_text":"Tap X target creatures."}"#,
        "Tap X target creatures.",
    );

    let near_miss = r#"{"oracle_id":"b4541f38-23c1-4f51-a35b-0b222cdaed2c","name":"Riptide","layout":"normal","mana_cost":"{U}","type_line":"Instant","oracle_text":"Tap all blue creatures you control."}"#;
    let controlled = compile(near_miss);
    assert!(controlled.abilities[0].program.operations.iter().any(|op| matches!(op, Operation::SelectMatching { predicate: vizier_rules::ObjectPredicate::All(terms), .. } if terms.contains(&vizier_rules::ObjectPredicate::ControlledBy(0)))));
    let base_ruleset = ruleset;
    let card_ruleset =
        ruleset_for_cards(&base_ruleset, std::slice::from_ref(&word)).expect("word ruleset");
    let catalog = build_catalog(vec![word], &card_ruleset).expect("word catalog");
    assert!(
        catalog.abilities[0]
            .traits
            .contains(&AbilityTrait::TargetsEqualChosenX)
    );
}

/// The predicate a node-lowered spell selects its object set by.
pub(crate) fn selected_set(card: &crate::CompiledCard) -> vizier_rules::ObjectPredicate {
    assert!(card.abilities[0].display.is_some());
    card.abilities[0]
        .program
        .operations
        .iter()
        .find_map(|operation| {
            if let Operation::SelectMatching { predicate, .. } = operation {
                Some(predicate.clone())
            } else {
                None
            }
        })
        .expect("selected set")
}

/// The constant power and toughness changes a node-lowered set pump
/// captures.
pub(crate) fn set_change(card: &crate::CompiledCard) -> Vec<i64> {
    card.abilities[0]
        .program
        .operations
        .iter()
        .filter_map(|operation| {
            if let Operation::ConstInt { value, .. } = operation {
                Some(*value)
            } else {
                None
            }
        })
        .collect()
}

/// One observable step of a node-lowered program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    Int(i64),
    Bool(bool),
    Event(vizier_rules::ProposalKind),
    Action(vizier_rules::ActionKind),
}

/// The constants, events and actions of a node-lowered ability, in program
/// order, nested blocks included. The ability must be node-lowered.
pub(crate) fn steps(ability: &crate::CompiledAbility) -> Vec<Step> {
    fn walk(operations: &[Operation], steps: &mut Vec<Step>) {
        for operation in operations {
            match operation {
                Operation::ConstInt { value, .. } => steps.push(Step::Int(*value)),
                Operation::ConstBool { value, .. } => steps.push(Step::Bool(*value)),
                Operation::ProposeEvent { kind, .. }
                | Operation::ProposeEventWithResult { kind, .. } => steps.push(Step::Event(*kind)),
                Operation::ApplyAction { kind, .. } => steps.push(Step::Action(*kind)),
                Operation::ProposeZoneMoveThen { operations, .. } => {
                    steps.push(Step::Event(vizier_rules::ProposalKind::ZoneMove));
                    walk(operations, steps);
                }
                Operation::If {
                    then_operations,
                    else_operations,
                    ..
                } => {
                    walk(then_operations, steps);
                    walk(else_operations, steps);
                }
                Operation::ForEach { operations, .. }
                | Operation::Simultaneous { operations, .. } => walk(operations, steps),
                _ => {}
            }
        }
    }
    assert!(ability.display.is_some(), "node-lowered ability");
    let mut steps = Vec::new();
    walk(&ability.program.operations, &mut steps);
    steps
}
