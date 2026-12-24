//! Optional random discard at the attached creature controller's upkeep.

use crate::{
    AbilityKind, AbilitySpec, EffectRecipient, EffectSpec, NumberExpr, TriggerControllerScope,
    TriggerEventKind, TriggerStep, TriggerSubject,
};
use vizier_rules::Program;

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let trigger = spec.trigger.as_ref()?;
    if spec.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::AttachedController
        || trigger.subject != TriggerSubject::AttachedObject
    {
        return None;
    }
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::Optional {
            chooser: Some(EffectRecipient::TriggerEventPlayer),
            effects,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if effects.iter().map(Box::as_ref).collect::<Vec<_>>()
        != [
            &EffectSpec::RandomDiscard {
                count: NumberExpr::Constant(1),
                recipient: EffectRecipient::TriggerEventPlayer,
            },
            &EffectSpec::SetTapped {
                tapped: false,
                recipient: EffectRecipient::AttachedObject,
            },
        ]
    {
        return None;
    }

    Some(vizier_content_magic::attached_upkeep_discard::program())
}

#[cfg(test)]
pub(crate) mod tests {
    use vizier_rules::{ActionKind, Operation, QueryKind};

    pub(crate) fn attached_upkeep_random_discard_only_untaps_after_the_discard() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000095","name":"Any Apathy Aura","layout":"normal","mana_cost":"{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature doesn't untap during its controller's untap step.\nAt the beginning of the upkeep of enchanted creature's controller, that player may discard a card at random. If the player does, untap that creature.","keywords":["Enchant"]}"#;
        let compiled = crate::compile_json_line(source, &ruleset).expect("compiled Apathy");
        let program = &compiled.abilities.last().expect("upkeep trigger").program;
        assert!(matches!(
            program.operations.as_slice(),
            [
                Operation::Query { kind: QueryKind::PlayerHandSize, .. },
                Operation::ConstInt { value: 0, .. },
                Operation::CompareInt { .. },
                Operation::If { then_operations, else_operations, .. },
                Operation::Return,
            ] if else_operations.is_empty()
                && matches!(then_operations.as_slice(), [
                    Operation::Select { .. },
                    Operation::Choose { .. },
                    Operation::If { then_operations, else_operations, .. },
                ] if else_operations.is_empty()
                    && matches!(then_operations.as_slice(), [
                        Operation::ConstInt { value: 1, .. },
                        Operation::ApplyAction { kind: ActionKind::DiscardRandom, .. },
                        Operation::AsTarget { .. },
                        Operation::ConstBool { value: false, .. },
                        Operation::ApplyAction { kind: ActionKind::SetObjectTapped, .. },
                    ]))
        ));
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .expect("rendered card");
        assert!(rendered.contains(
            "At the beginning of the upkeep of enchanted creature's controller, that player may discard a card at random. If the player does, untap that creature."
        ));
    }
}
