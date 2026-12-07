use super::*;
use vizier_core::CheckedI64;

type Cost = LockedCost<String, u8, u16, i64>;

#[test]
fn component_identity_and_adjustment_stages_preserve_recording_order() {
    let mut cost = Cost::from_kinds(["first".into(), "second".into()]).unwrap();
    for source in [3, 4] {
        cost.push_component(
            "additional".into(),
            Some(source),
            Some(CostStage::Additional),
        )
        .unwrap();
    }
    assert_eq!(
        cost.components.iter().map(|c| c.id.0).collect::<Vec<_>>(),
        [0, 1, 2, 3]
    );
    assert_eq!(cost.components[2].source, Some(3));
    assert_eq!(cost.components[3].source, Some(4));
    for source in [5, 6] {
        cost.record_adjustments(AppliedAdjustments {
            increases: vec![CostAdjustment {
                source,
                amount: CheckedI64::ZERO,
            }],
            reductions: vec![CostAdjustment {
                source,
                amount: CheckedI64::new(2),
            }],
        });
    }
    cost.record_adjustments(AppliedAdjustments {
        increases: vec![],
        reductions: vec![],
    });
    assert_eq!(
        cost.calculation_order,
        [
            CostStage::Additional,
            CostStage::Additional,
            CostStage::Increase,
            CostStage::Reduction
        ]
    );
    assert_eq!(
        cost.increases.iter().map(|a| a.source).collect::<Vec<_>>(),
        [5, 6]
    );
    assert_eq!(
        cost.reductions.iter().map(|a| a.amount).collect::<Vec<_>>(),
        [CheckedI64::new(2); 2]
    );
}

fn all_fields() -> Cost {
    let mut cost = Cost::from_kinds(["ordinary".into()]).unwrap();
    cost.components[0].source = Some(1);
    cost.alternatives = [2, 3]
        .into_iter()
        .map(|source| CostAlternative {
            id: u16::from(source),
            source: source + 2,
            components: vec![CostComponent {
                id: CostComponentId(u32::from(source)),
                kind: format!("alternative-{source}"),
                source: Some(source),
            }],
        })
        .collect();
    cost.selected_alternative = Some(3);
    cost.additions = vec![CostAdjustment {
        source: 6,
        amount: CheckedI64::new(2),
    }];
    cost.increases = vec![CostAdjustment {
        source: 7,
        amount: CheckedI64::new(3),
    }];
    cost.reductions = vec![CostAdjustment {
        source: 8,
        amount: CheckedI64::new(4),
    }];
    cost.minimums = vec![CostMinimum {
        source: 9,
        minimum: CheckedI64::new(5),
    }];
    cost.chosen_variables.insert(10, 11);
    cost.calculation_order = vec![
        CostStage::Alternative,
        CostStage::Additional,
        CostStage::Increase,
        CostStage::Reduction,
        CostStage::Minimum,
    ];
    cost
}

#[test]
fn rebinding_preserves_every_field_and_the_existing_callback_order() {
    let cost = all_fields();
    let mut visited = vec![];
    let mapped = cost
        .try_map_sources(|source| {
            visited.push(*source);
            Ok::<_, ()>(u16::from(*source) + 100)
        })
        .unwrap();
    assert_eq!(visited, [1, 2, 3, 4, 5, 6, 7, 8, 9]);
    assert_eq!(mapped.components[0].source, Some(101));
    assert_eq!(mapped.alternatives[1].source, 105);
    assert_eq!(mapped.selected_alternative, Some(3));
    assert_eq!(mapped.chosen_variables, cost.chosen_variables);
    assert_eq!(mapped.calculation_order, cost.calculation_order);
    let restored = mapped
        .try_map_sources(|source| u8::try_from(source - 100))
        .unwrap();
    assert_eq!(restored, cost);
}

#[test]
fn failed_rebinding_stops_at_the_missing_source_without_changing_the_cost() {
    let cost = all_fields();
    for refusal in 1..=9 {
        let mut visited = vec![];
        let result = cost.try_map_sources(|source| {
            visited.push(*source);
            if *source == refusal {
                Err("unbound")
            } else {
                Ok(u16::from(*source))
            }
        });
        assert_eq!(result, Err("unbound"));
        assert_eq!(visited, (1..=refusal).collect::<Vec<_>>());
        assert_eq!(cost, all_fields());
    }
}

#[test]
fn later_groups_do_not_reorder_already_recorded_stages() {
    let mut cost = Cost::from_kinds([]).unwrap();
    cost.calculation_order = vec![CostStage::Increase];
    cost.push_component("sacrifice".into(), None, Some(CostStage::Additional))
        .unwrap();
    cost.record_adjustments(AppliedAdjustments {
        increases: vec![CostAdjustment {
            source: 1,
            amount: CheckedI64::new(3),
        }],
        reductions: vec![CostAdjustment {
            source: 2,
            amount: CheckedI64::new(1),
        }],
    });
    assert_eq!(
        cost.calculation_order,
        [
            CostStage::Increase,
            CostStage::Additional,
            CostStage::Reduction
        ]
    );
    assert_eq!(cost.components[0].id, CostComponentId(0));
    assert!(cost.alternatives.is_empty() && cost.selected_alternative.is_none());
    assert!(
        cost.additions.is_empty() && cost.minimums.is_empty() && cost.chosen_variables.is_empty()
    );
}
