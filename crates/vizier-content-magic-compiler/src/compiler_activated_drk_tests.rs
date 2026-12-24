fn drk_assigned_activated_abilities_compile_to_typed_effects() {
    use vizier_rules::{Operation, ProposalKind, RegionKind};
    let ruleset = default_ruleset().expect("ruleset");
    let eater_source = r#"{"oracle_id":"3c414ace-fd04-4fac-9379-24f5910f20e4","name":"Eater of the Dead","layout":"normal","mana_cost":"{4}{B}","type_line":"Creature — Horror","oracle_text":"{0}: If this creature is tapped, exile target creature card from a graveyard and untap this creature.","power":"3","toughness":"4"}"#;
    crate::compile_oracle_fixture(eater_source, &ruleset).expect("Eater of the Dead");
    let city_source = r#"{"oracle_id":"043192d8-6077-46c3-b43f-b7caf6762869","name":"City of Shadows","layout":"normal","mana_cost":"","type_line":"Land","oracle_text":"{T}, Exile a creature you control: Put a storage counter on this land.\n{T}: Add {C} for each storage counter on this land."}"#;
    let city = crate::compile_oracle_fixture(city_source, &ruleset).expect("City of Shadows");
    let source = r#"{"oracle_id":"c84adca4-19dd-432d-a363-e98d3b699af8","name":"Necropolis","layout":"normal","mana_cost":"{5}","type_line":"Artifact Creature — Wall","oracle_text":"Defender (This creature can't attack.)\nExile a creature card from your graveyard: Put X +0/+1 counters on this creature, where X is the exiled card's mana value.","power":"0","toughness":"1","keywords":["Defender"]}"#;
    let paid = crate::compile_oracle_fixture(source, &ruleset).expect("Necropolis");
    let robbers = r#"{"oracle_id":"6698b059-f1ed-4023-9d44-fbdf39fb159a","name":"Grave Robbers","layout":"normal","mana_cost":"{1}{B}{B}","type_line":"Creature — Human Rogue","oracle_text":"{B}, {T}: Exile target artifact card from a graveyard. You gain 2 life.","power":"1","toughness":"1"}"#;
    let node = crate::compile_oracle_fixture(robbers, &ruleset).expect("Grave Robbers");
    let ability = &node.abilities[0];
    assert!(matches!(
        ability.program.operations.as_slice(),
        [
            Operation::ValidateTarget { target_spec: 1, .. },
            Operation::ResolveRegion {
                kind: RegionKind::Exile,
                ..
            },
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                ..
            },
            Operation::ConstInt { value: 2, .. },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                ..
            },
            Operation::Return,
        ]
    ));

    let city_evidence = crate::draft_evidence(std::slice::from_ref(&city)).expect("City evidence");
    crate::compile_oracle_fixture_artifact(city_source, &city_evidence).expect("City cardpack");

    let activation = paid
        .abilities
        .iter()
        .find(|a| a.spec.activation.is_some())
        .unwrap();
    let [source, card] = activation.program.parameters.as_slice() else {
        panic!("source and payment")
    };
    assert!(matches!(activation.program.operations.as_slice(),[
        Operation::ValidateTarget{target,target_spec:0},
        Operation::Query{out:amount,kind:vizier_rules::QueryKind::ObjectManaValue,inputs},
        Operation::ConstInt{out:kind,value},
        Operation::ProposeEvent{kind:vizier_rules::ProposalKind::CounterChange,inputs:change},
        Operation::Return,
    ] if source==target && inputs == &[*card] && *value == crate::CounterKind::PlusZeroPlusOne.runtime_tag()
        && change == &[*source,*kind,*amount]));
}
