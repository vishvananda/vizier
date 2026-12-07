use vizier_rules::{Operation, ValueType};

use crate::{ReminderPolicy, ResolutionNumberExpression, RulesTextRenderer};

pub(super) fn assert_variable_source_counter_mana_compiles_pays_and_renders() {
    let source = r#"{"oracle_id":"00000000-0000-0000-0000-000000000304","name":"Any Mana Battery","layout":"normal","mana_cost":"{4}","type_line":"Artifact","oracle_text":"{2}, {T}: Put a charge counter on this artifact.\n{T}, Remove any number of charge counters from this artifact: Add {B}, then add an additional {B} for each charge counter removed this way.","power":null,"toughness":null,"keywords":[],"produced_mana":null,"colors":[],"color_identity":[]}"#;
    let ruleset = crate::default_ruleset().expect("ruleset");
    let card = crate::compile_json_line(source, &ruleset).expect("battery compiles");
    let ability = card
        .abilities
        .iter()
        .find(|ability| {
            ability.spec.activation.as_ref().is_some_and(|activation| {
                activation.mana_ability
                    && activation.taps_source
                    && ability
                        .spec
                        .resolution_payment
                        .as_ref()
                        .is_some_and(|payment| {
                            matches!(
                                payment.cost,
                                crate::ResolutionPaymentCostSpec::SourceCounters {
                                    counter: crate::CounterKind::Charge,
                                    amount: ResolutionNumberExpression::ResolutionVariable {
                                        variable: 0
                                    },
                                }
                            )
                        })
            })
        })
        .expect("announcement-time counter payment");
    assert!(matches!(
        ability.spec.effects.as_slice(),
        [crate::EffectSpec::Primitive(crate::EffectPrimitive::ProduceResources {
            choices,
            dynamic_count: Some(ResolutionNumberExpression::ActivationVariable { variable: 0 }),
            ..
        })] if choices == &[vec![crate::ManaColor::Black]]
    ));

    let evidence = crate::draft_evidence(std::slice::from_ref(&card)).expect("evidence");
    let artifact = crate::compile_cardpack_artifact(source, &evidence).expect("artifact");
    let pack = crate::load_cardpack(&artifact).expect("load artifact");
    let definition = pack
        .catalog
        .abilities
        .iter()
        .find(|ability| {
            ability.activation_time_source_counter_payment()
                == Some((crate::CounterKind::Charge, 0))
        })
        .expect("loaded announcement-time counter payment");
    let program = pack
        .catalog
        .program(definition.programs.resolution.expect("program"))
        .expect("loaded program");
    assert_eq!(
        program
            .parameters
            .iter()
            .map(|parameter| parameter.value_type)
            .collect::<Vec<_>>(),
        [ValueType::Player, ValueType::Int]
    );
    assert!(
        program
            .operations
            .iter()
            .any(|operation| matches!(operation, Operation::CheckedAdd { .. }))
    );
    let rendered = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id)
        .plain_text(&pack.catalog)
        .expect("rendered rules text");
    assert_eq!(
        rendered,
        "{2}, {T}: Put a charge counter on this artifact.\n{T}, Remove any number of charge counters from this artifact: Add {B}, then add an additional {B} for each charge counter removed this way."
    );
}
