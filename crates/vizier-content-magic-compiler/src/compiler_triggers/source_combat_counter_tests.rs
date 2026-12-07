use crate::{
    CounterChangeAmount, EffectRecipient, EffectSpec, TargetSpecPredicate, TriggerSubject,
};
use vizier_rules::{Operation, ProgramKind, ProposalKind, Register, ValueType};

pub(crate) fn combat_counter_preserves_trigger_and_counter_proposal() {
    let ruleset = crate::default_ruleset().expect("ruleset");
    let counter = crate::CounterKind::PlusOnePlusOne;
    let text = format!(
        "Whenever this creature deals combat damage to a player, put a {} counter on it.",
        counter.source_name()
    );
    let source = serde_json::json!({
        "oracle_id": "00000000-0000-4000-8000-00000000cc01",
        "name": "Generic Combat Grower", "layout": "normal", "type_line": "Creature — Warrior",
        "oracle_text": text, "power": "2", "toughness": "4"
    })
    .to_string();
    let card = crate::compile_json_line(&source, &ruleset).expect("combat counter");
    let spec = &card.abilities[0].spec;
    let trigger = spec.trigger.as_ref().expect("trigger");
    assert_eq!(trigger.subject, TriggerSubject::SourceCombatDamage);
    assert_eq!(trigger.object_filter, Some(TargetSpecPredicate::Player));
    assert_eq!(
        spec.effects,
        [EffectSpec::Primitive(
            crate::EffectPrimitive::ChangeObjectCounters {
                optional: false,
                counter: Some(counter),
                amount: CounterChangeAmount::Fixed(1),
                recipient: EffectRecipient::Source,
            }
        )]
    );
    let program = &card.abilities[0].program;
    let subject = Register::new(0, ValueType::Target);
    let amount = Register::new(1, ValueType::Int);
    let kind = Register::new(2, ValueType::Int);
    assert_eq!(program.kind, ProgramKind::TriggerResolution);
    assert_eq!(program.parameters, [subject]);
    assert_eq!(
        program.operations,
        [
            Operation::ConstInt {
                out: amount,
                value: 1
            },
            Operation::ConstInt {
                out: kind,
                value: counter.runtime_tag()
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![subject, kind, amount]
            },
            Operation::Return,
        ]
    );
    let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked");
    let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
    crate::catalog_ability_shapes(&catalog).expect("typed decoding");
    let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(rendered.is_complete(), "{:?}", rendered.errors);
    assert_eq!(rendered.plain_text(&catalog).expect("text"), text);
    for change_event in [true, false] {
        let mut mutant = catalog.clone();
        let trigger = mutant.abilities[0].trigger.as_mut().expect("trigger");
        if change_event {
            trigger.subject = vizier_content_magic::TriggerSubject::Source;
        } else {
            trigger.object_filter = None;
        }
        let rendered = crate::RulesTextRenderer::new(&mutant, crate::ReminderPolicy::None)
            .render_card(mutant.cards[0].id);
        assert!(!rendered.is_complete());
    }
}
