use super::*;
use crate::{CounterKind, ReminderPolicy, RulesTextRenderer, TargetSpecPredicate};
use vizier_rules::{ActionKind, Operation, ProposalKind};

pub(crate) fn check_noncreature_oil() {
    noncreature_counter_uses_typed_cast_filter_and_shared_primitive();
    counter_cost_draw_then_scry_preserves_cost_order_and_text();
}

fn compile(text: &str) -> crate::CompiledCard {
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000b472",
        "name": "Generic Oil Observer", "layout": "normal",
        "type_line": "Creature", "power": "2", "toughness": "3",
        "oracle_text": text
    })
    .to_string();
    let rules = crate::default_ruleset().unwrap();
    let compiled = crate::compile_oracle_fixture(&source, &rules).expect("generic oil observer");
    let evidence = crate::draft_evidence(std::slice::from_ref(&compiled)).unwrap();
    let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
    let pack = crate::load_cardpack(&bytes).unwrap();
    let rendered = RulesTextRenderer::new(&pack.catalog, ReminderPolicy::None)
        .render_card(pack.catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&pack.catalog).unwrap(), text);
    compiled
}

fn noncreature_counter_uses_typed_cast_filter_and_shared_primitive() {
    let card =
        compile("Whenever you cast a noncreature spell, put an oil counter on this creature.");
    let ability = &card.abilities[0];
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, crate::TriggerEventKind::SpellCast);
    assert_eq!(
        trigger.controller_scope,
        TriggerControllerScope::SourceController
    );
    assert_eq!(
        trigger.object_filter,
        Some(TargetSpecPredicate::SpellNoncreature)
    );
    assert!(matches!(
        ability.spec.effects.as_slice(),
        [EffectSpec::Primitive(
            EffectPrimitive::ChangeObjectCounters {
                optional: false,
                counter: Some(CounterKind::Oil),
                amount: CounterChangeAmount::Fixed(1),
                recipient: EffectRecipient::Source,
            }
        )]
    ));
    assert!(ability.program.operations.iter().any(|operation| matches!(
        operation,
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            ..
        }
    )));
}

fn counter_cost_draw_then_scry_preserves_cost_order_and_text() {
    for count in [1, 2, vizier_rules::MAXIMUM_BOUNDED_ITEMS] {
        let card = compile(&format!(
            "{{U}}, Remove an oil counter from this creature: Draw a card, then scry {count}."
        ));
        let ability = &card.abilities[0];
        let activation = ability.spec.activation.as_ref().unwrap();
        assert_eq!(
            activation.source_counter_cost,
            Some(crate::SourceCounterCostSpec {
                counter: CounterKind::Oil,
                count: 1,
            })
        );
        assert_eq!(
            activation.mana_cost.as_ref().unwrap().symbols,
            [crate::ManaSymbol::Kind(crate::ManaKind::Blue)]
        );
        assert!(matches!(ability.spec.effects.as_slice(), [
            EffectSpec::Primitive(EffectPrimitive::Draw {
                count: crate::NumberExpr::Constant(1),
                recipient: EffectRecipient::AbilityController,
            }),
            EffectSpec::ReorderRegionTop { count: actual, .. },
        ] if *actual == count));
        let operations = &ability.program.operations;
        let draw = operations
            .iter()
            .position(|operation| {
                matches!(
                    operation,
                    Operation::ProposeEvent {
                        kind: ProposalKind::Draw,
                        ..
                    }
                )
            })
            .unwrap();
        let scry = operations
            .iter()
            .position(|operation| {
                matches!(
                    operation,
                    Operation::ApplyAction {
                        kind: ActionKind::ReorderRegionTop,
                        ..
                    }
                )
            })
            .unwrap();
        assert!(draw < scry);
    }
}
