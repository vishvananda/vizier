//! Source damage discard uses the existing damage observer and shared discard primitive.
use crate::{
    AbilityAst, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr, TargetSpecPredicate,
    TriggerSubject,
};

pub(super) mod tests {
    use super::*;
    use vizier_rules::{ActionKind, Operation, ProgramKind};

    pub(crate) fn damage_discard_compiles_lowers_and_round_trips() {
        let ruleset = crate::default_ruleset().unwrap();
        for (qualifier, subject) in [
            ("", TriggerSubject::Source),
            ("combat ", TriggerSubject::SourceCombatDamage),
        ] {
            let text = format!(
                "Whenever this creature deals {qualifier}damage to a player, that player discards a card."
            );
            for name in ["Generic Discard Attacker", "Unrelated Damage Witness"] {
                let source = serde_json::json!({"oracle_id":"00000000-0000-4000-8000-00000000dc01",
                    "name":name,"layout":"normal","type_line":"Creature","power":"3","toughness":"4","oracle_text":text});
                let compiled =
                    crate::compile_oracle_fixture(&source.to_string(), &ruleset).unwrap();
                let ability = &compiled.abilities[0];
                assert!(
                    matches!(&ability.ast, AbilityAst::TriggeredEffects { trigger, effects, .. }
                    if trigger.subject == subject && trigger.object_filter == Some(TargetSpecPredicate::Player)
                    && effects == &[EffectSpec::Primitive(EffectPrimitive::ChosenDiscard {
                        count: NumberExpr::Constant(1), player: EffectRecipient::TriggerEventPlayer,
                        chooser: EffectRecipient::TriggerEventPlayer })])
                );
                assert_eq!(ability.program.kind, ProgramKind::TriggerResolution);
                assert!(
                    matches!(ability.program.operations.as_slice(), [Operation::ApplyAction {
                    kind: ActionKind::DiscardChosen, inputs, continuation_slot: Some(0), .. }, Operation::Return]
                    if inputs.len() == 2 && inputs[0] == inputs[1])
                );
                let linked =
                    crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).unwrap();
                let catalog = crate::build_catalog(vec![compiled], &linked).unwrap();
                crate::catalog_ability_shapes(&catalog).unwrap();
                let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                    .render_card(catalog.cards[0].id);
                assert!(rendered.is_complete(), "{:?}", rendered.errors);
                assert_eq!(rendered.plain_text(&catalog).unwrap(), text);
            }
        }
    }
}
