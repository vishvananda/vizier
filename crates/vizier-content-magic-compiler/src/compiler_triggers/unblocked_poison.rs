#[cfg(test)]
use crate::TriggerSubject;

#[cfg(test)]
pub(crate) fn assert_unblocked_poison_contract() {
    let ruleset = crate::default_ruleset().expect("base ruleset");
    let card = crate::compiler::compile_oracle_fixture(
            r#"{"oracle_id":"00000000-0000-4000-8000-000000000392","name":"Generic Mosquito","layout":"normal","mana_cost":"{1}{B}","type_line":"Creature — Insect","oracle_text":"Flying\nWhenever this creature attacks and isn't blocked, defending player gets a poison counter. (A player with ten or more poison counters loses the game.)","power":"0","toughness":"1","keywords":["Flying"]}"#,
            &ruleset,
        )
        .expect("compile unblocked poison");
    let ability = card
        .abilities
        .iter()
        .find(|ability| ability.spec.kind == crate::AbilityKind::Triggered)
        .expect("compiled unblocked poison trigger");
    let trigger = ability
        .spec
        .trigger
        .as_ref()
        .expect("trigger specification");
    assert_eq!(trigger.event, crate::TriggerEventKind::AttackerUnblocked);
    assert_eq!(trigger.subject, TriggerSubject::Source);
    let linked =
        crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&card)).expect("linked ruleset");
    let catalog = crate::build_catalog(vec![card], &linked).expect("catalog");
    let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
        .render_card(catalog.cards[0].id);
    assert!(report.errors.is_empty(), "{:?}", report.errors);
    assert_eq!(
        report.plain_text(&catalog).expect("rules text"),
        "Flying\nWhenever this creature attacks and isn't blocked, defending player gets a poison counter."
    );
}
