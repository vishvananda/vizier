use super::*;
use crate::AnalysisHandle;
use crate::state::*;

fn fixture() -> (LockedCost, PaymentRecord) {
    let rule = RulesSource::Rule(RuleTag(104));
    let mut locked = LockedCost::mana(vec![ManaRequirement::Generic(2.into())]);
    locked.components[0].source = Some(rule.clone());
    locked.alternatives = vec![CostAlternative {
        id: 7,
        components: locked.components.clone(),
        source: RulesSource::Format(FormatRuleId(1)),
    }];
    locked.selected_alternative = Some(7);
    locked.additions = vec![CostAdjustment {
        source: rule.clone(),
        amount: 3.into(),
    }];
    locked.increases = vec![CostAdjustment {
        source: rule.clone(),
        amount: 4.into(),
    }];
    locked.reductions = vec![CostAdjustment {
        source: rule.clone(),
        amount: 5.into(),
    }];
    locked.minimums = vec![CostMinimum {
        source: rule.clone(),
        minimum: 2.into(),
    }];
    locked.chosen_variables =
        BTreeMap::from([(VariableId(0), 0.into()), (VariableId(1), 8.into())]);
    locked.calculation_order = vec![
        CostStage::Alternative,
        CostStage::Additional,
        CostStage::Increase,
        CostStage::Reduction,
        CostStage::Minimum,
    ];
    let payment = PaymentRecord {
        payments: vec![Payment {
            requirement: locked.components[0].id,
            source: rule,
            produced_by: EventSeq(90),
            amount: 2.into(),
            riders: vec![ManaRiderId(1)],
            kind: ManaKind::Blue,
            snow: true,
            restrictions: vec![
                ManaRestrictionId::cast_spell_with_card_type(
                    vizier_content_magic::CardTypeId::from_index(1),
                )
                .unwrap(),
            ],
        }],
    };
    (locked, payment)
}

fn export_source(source: &RulesSource) -> Result<SemanticCostSource, SimulationError> {
    match source {
        RulesSource::Rule(rule) => Ok(SemanticCostSource::Rule(*rule)),
        RulesSource::Format(rule) => Ok(SemanticCostSource::Format(*rule)),
        RulesSource::Object(_) | RulesSource::Ability(_) => {
            Err(SimulationError::IncompleteKnowledge)
        }
    }
}

fn local_source(source: &SemanticCostSource) -> Result<RulesSource, SimulationError> {
    match source {
        SemanticCostSource::Rule(rule) => Ok(RulesSource::Rule(*rule)),
        SemanticCostSource::Format(rule) => Ok(RulesSource::Format(*rule)),
        SemanticCostSource::Object(_) | SemanticCostSource::Ability(_) => {
            Err(SimulationError::IncompleteKnowledge)
        }
    }
}

#[test]
fn spell_self_source_binds_only_the_intrinsic_locked_increase() {
    let self_source =
        SemanticCostSource::Object(SemanticObjectReference::Present(AnalysisHandle(7)));
    let predecessor = RulesSource::Rule(RuleTag(77));
    let (locked, payment) = fixture();
    let mut events = PaymentEvents::new(EventSeq(100));
    let mut facts = export(Some(&locked), &payment, export_source, |event| {
        events.bind(*event)
    })
    .expect("facts");
    facts.locked.as_mut().unwrap().increases[0].source = self_source;
    let profile = IntrinsicSpellCosts {
        self_increase: true,
        self_reduction: false,
    };
    let (bound, _) = facts
        .reconstruct_spell_intrinsic(self_source, &predecessor, profile, local_source, |_| {
            Ok(EventSeq(1))
        })
        .expect("intrinsic source");
    assert_eq!(bound.expect("locked cost").increases[0].source, predecessor);

    let mut forged = facts.clone();
    forged
        .locked
        .as_mut()
        .unwrap()
        .additions
        .push(CostAdjustment {
            source: self_source,
            amount: 1.into(),
        });
    assert_eq!(
        forged.reconstruct_spell_intrinsic(
            self_source,
            &RulesSource::Rule(RuleTag(77)),
            profile,
            local_source,
            |_| Ok(EventSeq(1)),
        ),
        Err(SimulationError::IncompleteKnowledge)
    );
}

#[test]
fn affinity_self_source_keeps_other_cost_and_payment_sources_protected() {
    let self_source =
        SemanticCostSource::Object(SemanticObjectReference::Present(AnalysisHandle(7)));
    let predecessor = RulesSource::Rule(RuleTag(77));
    let (locked, payment) = fixture();
    let mut facts = export(Some(&locked), &payment, export_source, |_| {
        Ok(SemanticPaymentEvent(1))
    })
    .unwrap();
    facts.locked.as_mut().unwrap().reductions[0].source = self_source;
    let profile = IntrinsicSpellCosts {
        self_increase: false,
        self_reduction: true,
    };
    let restore = |facts: &SemanticPaidCost, profile| {
        facts.reconstruct_spell_intrinsic(self_source, &predecessor, profile, local_source, |_| {
            Ok(EventSeq(1))
        })
    };
    let (bound, _) = restore(&facts, profile).unwrap();
    let bound = bound.unwrap();
    assert_eq!(bound.reductions[0].source, predecessor);
    assert_eq!(bound.increases[0].source, RulesSource::Rule(RuleTag(104)));
    assert_eq!(
        restore(&facts, IntrinsicSpellCosts::default()),
        Err(SimulationError::IncompleteKnowledge)
    );
    let mut denied = Vec::new();
    let mut additions = facts.clone();
    additions.locked.as_mut().unwrap().additions[0].source = self_source;
    denied.push(additions);
    let mut increases = facts.clone();
    increases.locked.as_mut().unwrap().increases[0].source = self_source;
    denied.push(increases);
    let mut minimums = facts.clone();
    minimums.locked.as_mut().unwrap().minimums[0].source = self_source;
    denied.push(minimums);
    let mut components = facts.clone();
    components.locked.as_mut().unwrap().components[0].source = Some(self_source);
    denied.push(components);
    let mut alternatives = facts.clone();
    alternatives.locked.as_mut().unwrap().alternatives[0].source = self_source;
    denied.push(alternatives);
    let mut payment = facts.clone();
    payment.payment.payments[0].source = self_source;
    denied.push(payment);
    let mut foreign = facts;
    foreign
        .locked
        .as_mut()
        .unwrap()
        .reductions
        .push(CostAdjustment {
            source: SemanticCostSource::Object(SemanticObjectReference::Present(AnalysisHandle(8))),
            amount: 1.into(),
        });
    denied.push(foreign);
    for forged in denied {
        assert_eq!(
            restore(&forged, profile),
            Err(SimulationError::IncompleteKnowledge)
        );
    }
}

#[test]
fn semantic_costs_preserve_every_locked_field_and_paid_property() {
    let (locked, payment) = fixture();
    let mut events = PaymentEvents::new(EventSeq(100));
    let facts = export(Some(&locked), &payment, export_source, |event| {
        events.bind(*event)
    })
    .unwrap();
    assert_eq!(events.ordered(), vec![SemanticPaymentEvent(1)]);
    let (restored, paid) = facts
        .reconstruct(local_source, |_| Ok(EventSeq(2)))
        .unwrap();
    assert_eq!(restored.unwrap(), locked);
    let mut expected = payment;
    expected.payments[0].produced_by = EventSeq(2);
    assert_eq!(paid, expected);
    assert!(
        facts
            .reconstruct(
                |_| Err(SimulationError::IncompleteKnowledge),
                |_| Ok(EventSeq(2))
            )
            .is_err()
    );
    assert!(
        facts
            .reconstruct(local_source, |_| Err(SimulationError::IncompleteKnowledge))
            .is_err()
    );
}

#[test]
fn semantic_costs_share_payment_events_without_private_count_gaps() {
    let (locked, mut payment) = fixture();
    payment.payments.push(payment.payments[0].clone());
    payment.payments[1].produced_by = EventSeq(20);
    let mut events = PaymentEvents::new(EventSeq(100));
    let first = export(Some(&locked), &payment, export_source, |event| {
        events.bind(*event)
    })
    .unwrap();
    let second = export(Some(&locked), &payment, export_source, |event| {
        events.bind(*event)
    })
    .unwrap();
    assert_eq!(first, second);
    assert_eq!(
        events.ordered(),
        vec![SemanticPaymentEvent(2), SemanticPaymentEvent(1)]
    );
    payment.payments[0].produced_by = EventSeq(999);
    payment.payments[1].produced_by = EventSeq(555);
    let mut twin = PaymentEvents::new(EventSeq(1000));
    let facts = export(Some(&locked), &payment, export_source, |event| {
        twin.bind(*event)
    })
    .unwrap();
    assert_eq!(first, facts);
    assert_eq!(
        twin.ordered(),
        vec![SemanticPaymentEvent(2), SemanticPaymentEvent(1)]
    );
    let mut invalid = PaymentEvents::new(EventSeq(0));
    assert!(invalid.bind(EventSeq(1)).is_err());
    let mut bounded = PaymentEvents::new(EventSeq(2000));
    for event in 0..1024 {
        bounded.bind(EventSeq(event)).unwrap();
    }
    assert_eq!(bounded.bind(EventSeq(7)).unwrap(), SemanticPaymentEvent(8));
    assert!(bounded.bind(EventSeq(1024)).is_err());
}

#[test]
fn semantic_costs_reject_invalid_costs_and_unbounded_nested_records() {
    let (locked, payment) = fixture();
    let mut events = PaymentEvents::new(EventSeq(100));
    let facts = export(Some(&locked), &payment, export_source, |event| {
        events.bind(*event)
    })
    .unwrap();
    for kind in 0..5 {
        let mut invalid = facts.clone();
        match kind {
            0 => invalid.payment.payments[0].requirement = CostComponentId(90),
            1 => invalid.payment.payments[0].amount = 0.into(),
            2 => invalid.payment.payments[0].riders.push(ManaRiderId(1)),
            3 => invalid.locked.as_mut().unwrap().selected_alternative = Some(8),
            _ => {
                let component = invalid.locked.as_ref().unwrap().components[0].clone();
                invalid.locked.as_mut().unwrap().components.push(component);
            }
        }
        assert!(
            invalid
                .reconstruct(local_source, |_| Ok(EventSeq(1)))
                .is_err()
        );
    }
    for kind in 0..4 {
        let mut invalid = facts.clone();
        match kind {
            0 => invalid.payment.payments[0].riders = vec![ManaRiderId(1); 1025],
            1 => {
                invalid.locked.as_mut().unwrap().alternatives[0].components =
                    vec![invalid.locked.as_ref().unwrap().components[0].clone(); 1025];
            }
            2 => {
                invalid.locked.as_mut().unwrap().chosen_variables =
                    (0..65).map(|id| (VariableId(id), 0.into())).collect();
            }
            _ => invalid.payment.payments = vec![invalid.payment.payments[0].clone(); 1025],
        }
        assert!(matches!(
            invalid.reconstruct(|_| panic!("bound first"), |_| panic!("bound first")),
            Err(SimulationError::WorkBudget)
        ));
    }
    assert!(
        export(None, &payment, export_source, |_| Ok(SemanticPaymentEvent(
            1
        )))
        .is_err()
    );
    let empty = export(
        None,
        &PaymentRecord { payments: vec![] },
        export_source,
        |_| Ok(SemanticPaymentEvent(1)),
    )
    .unwrap();
    assert!(empty.locked.is_none());
    assert!(empty.payment.payments.is_empty());
}
