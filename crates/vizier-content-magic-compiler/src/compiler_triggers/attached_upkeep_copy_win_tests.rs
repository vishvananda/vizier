use crate::{TriggerControllerScope, TriggerStep, TriggerSubject};

pub(crate) fn attached_artifact_copy_and_same_name_win_trigger_compiles() {
    let source: crate::CardSource = serde_json::from_value(serde_json::json!({
        "oracle_id": "39d8406a-90c3-460c-b4e8-0f590573db51",
        "name": "Mechanized Production",
        "layout": "normal", "type_line": "Enchantment — Aura", "mana_cost": "{2}{U}{U}",
        "oracle_text": "Enchant artifact you control\nAt the beginning of your upkeep, create a token that's a copy of enchanted artifact. Then if you control eight or more artifacts with the same name as one another, you win the game.",
        "keywords": ["Enchant"]
    })).unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let rules = crate::default_ruleset().unwrap();
    let card = compiler.compile(&source, &rules).unwrap();
    let ability = card
        .abilities
        .iter()
        .find(|ability| {
            vizier_content_magic::artifact_name_group_program::minimum(&ability.program) == Some(8)
        })
        .unwrap();
    let trigger = ability.spec.trigger.as_ref().unwrap();
    assert_eq!(trigger.step, Some(TriggerStep::Upkeep));
    assert_eq!(
        trigger.controller_scope,
        TriggerControllerScope::SourceController
    );
    assert_eq!(trigger.subject, TriggerSubject::AttachedObject);
}
