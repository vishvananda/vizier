use super::*;
use serde_json::json;
use vizier_content_magic::event_parameter;
use vizier_rules::{ObjectPredicate, StackFact};

fn printed(text: &str) -> crate::CompiledCard {
    let source = super::super::tests::probe_source("Artifact", text);
    let rules = crate::default_ruleset().unwrap();
    let (path, result) = crate::OracleGrammarCompiler::shared()
        .unwrap()
        .compile_with_path(&source, &rules);
    assert_eq!(path, super::super::CompilePath::Node, "{result:?}");
    let card = result.unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card.clone()], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
    card
}

fn observer(card: &crate::CompiledCard) -> &crate::CompiledAbility {
    card.abilities
        .iter()
        .find(|ability| ability.spec.trigger.as_ref().is_some_and(observes))
        .expect("an observer of a stack object")
}

/// The trigger, or every recorded gap.
fn lowered(event: serde_json::Value) -> Result<NodeTrigger, String> {
    let event: ir::EventSpec = serde_json::from_value(event).unwrap();
    let mut lowering = Lowering::default();
    let trigger = if matches!(event, ir::EventSpec::Activated { .. }) {
        event_activated::lower(&mut lowering, &event)
    } else {
        cast_or_activation(&mut lowering, &event)
    };
    trigger.map_err(|_| format!("{:?}", lowering.into_refusals()))
}

fn you() -> serde_json::Value {
    json!({"kind":"One","args":{"kind":"AbilityController"}})
}

fn on_stack(kind: &serde_json::Value) -> serde_json::Value {
    json!({"kind":"OnStack","args":kind})
}

fn not(filter: &serde_json::Value) -> serde_json::Value {
    json!({"kind":"Not","args":filter})
}

fn all(parts: &serde_json::Value) -> serde_json::Value {
    json!({"kind":"AllOf","args":parts})
}

fn activated(abilities: &serde_json::Value) -> serde_json::Value {
    json!({"Activated":{"players":you(),"abilities":abilities}})
}

/// The facts about the stack that the filter of a trigger tests.
fn facts(trigger: &crate::TriggerSpec) -> Vec<StackFact> {
    let Some(TargetSpecPredicate::StackObject {
        matching: Some(matching),
        ..
    }) = &trigger.object_filter
    else {
        return Vec::new();
    };
    let mut facts = Vec::new();
    matching.predicate.visit(&mut |part| {
        if let ObjectPredicate::OnStack(fact) = part {
            facts.push(*fact);
        }
    });
    facts
}

#[test]
fn an_activation_with_a_target_names_the_ability_on_the_stack() {
    let card = printed(
        "Whenever you activate an ability that targets a creature or player, copy that ability. \
         You may choose new targets for the copy.",
    );
    let ability = observer(&card);
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, TriggerEventKind::AbilityActivated);
    assert!(trigger.additional_events.is_empty());
    assert!(matches!(
        &trigger.object_filter,
        Some(TargetSpecPredicate::StackObject { kinds, .. }) if *kinds == StackKinds::ACTIVATED
    ));
    assert_eq!(
        ability.trigger_captures,
        Some(vec![TriggerCapture::ActivatedStackAbility])
    );
    // The source of the trigger never takes the place of the ability.
    assert!(event_parameter(&ability.program, EventRole::Object).is_some());
}

#[test]
fn one_created_trigger_observes_a_cast_or_an_activation() {
    let card = printed(
        "{T}: When you next cast an instant spell, cast a sorcery spell, or activate a loyalty \
         ability this turn, copy that spell or ability twice. You may choose new targets for the \
         copies.",
    );
    let ability = observer(&card);
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.event, TriggerEventKind::SpellCast);
    assert_eq!(
        trigger.additional_events,
        [TriggerEventKind::AbilityActivated]
    );
    assert_eq!(
        ability.trigger_captures,
        Some(vec![TriggerCapture::ActivatedStackAbility])
    );
    assert!(event_parameter(&ability.program, EventRole::Object).is_some());
    let facts = facts(trigger);
    assert!(facts.contains(&StackFact::Spell));
    assert!(facts.contains(&StackFact::Activated));
    assert!(facts.contains(&StackFact::Loyalty));
}

#[test]
fn the_kind_of_ability_and_its_payment_are_separate_tests() {
    let trigger = lowered(activated(&all(&json!([
        on_stack(&json!({"Keyword":"Exhaust"})),
        not(&on_stack(&json!("Mana")))
    ]))))
    .unwrap();
    assert_eq!(
        trigger.spec.activation_kind_filter,
        TriggerActivationKindFilter::Exhaust
    );
    assert!(observes(&trigger.spec));
    let spent = |amount: i64| {
        json!({"kind":"ManaSpent","args":{"color":null,"sources":null,"payers":null,
            "comparison":"GreaterOrEqual","value":{"kind":"Constant","args":amount}}})
    };
    let trigger = lowered(activated(&all(&json!([
        not(&on_stack(&json!("Mana"))),
        spent(4)
    ]))))
    .unwrap();
    let four = vizier_rules::StackManaAmount::new(4).unwrap();
    assert_eq!(facts(&trigger.spec), [StackFact::ManaSpentAtLeast(four)]);
    // No amount is no test, and a larger one than the fact keeps is refused.
    for amount in [0, 200] {
        assert!(
            lowered(activated(&all(&json!([
                not(&on_stack(&json!("Mana"))),
                spent(amount)
            ]))))
            .is_err()
        );
    }
}

#[test]
fn an_activation_that_can_be_of_a_mana_ability_is_refused() {
    let targets = json!({"kind":"TargetsAny","args":{"kind":"Players","args":{"kind":"All"}}});
    assert!(lowered(activated(&targets)).is_ok());
    let of_source = json!({"kind":"AbilityOf","args":{"kind":"CardType","args":"Artifact"}});
    // One alternative without a target admits a mana ability.
    let mixed = json!({"kind":"AnyOf","args":[targets.clone(), of_source]});
    assert!(lowered(activated(&mixed)).is_err());
    let both = |abilities: serde_json::Value| {
        json!({"SpellOrActivation":{"players":you(),"spells":on_stack(&json!("Spell")),
            "abilities":abilities}})
    };
    assert!(lowered(both(targets)).is_ok());
    let error = lowered(both(json!({"kind":"Any"}))).unwrap_err();
    assert!(
        error.contains("an observed activation that can be of a mana ability"),
        "{error}"
    );
}
