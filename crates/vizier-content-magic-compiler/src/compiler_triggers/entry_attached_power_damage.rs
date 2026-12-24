//! Aura entry effects that tap the attached creature and damage its controller
//! for the creature's current power.

#[cfg(test)]
use crate::{AbilityAst, AbilityZone, EffectRecipient, EffectSpec};
#[cfg(test)]
use vizier_rules::{
    ActionKind, Operation, ProgramKind, ProposalKind, QueryKind, Register, ValueType,
};

#[cfg(test)]
pub(crate) fn tap_and_power_damage() -> (AbilityAst, &'static str, &'static str) {
    let mut ast = super::event_ast::source_zone_change_effect_ast(
        None,
        Some(AbilityZone::Battlefield),
        EffectSpec::SetTapped {
            tapped: true,
            recipient: EffectRecipient::AttachedObject,
        },
    );
    let AbilityAst::TriggeredEffects {
        trigger, effects, ..
    } = &mut ast
    else {
        unreachable!("source zone change creates a triggered ability");
    };
    trigger.controller_scope = crate::TriggerControllerScope::SourceController;
    effects.push(EffectSpec::Primitive(
        crate::EffectPrimitive::AttachedObjectDamage {
            amount: crate::NumberExpr::Variable(crate::NumberVariable::Star),
            recipient: EffectRecipient::AbilityController,
        },
    ));
    (
        ast,
        "trigger.aura_enters_tap_attached_and_damage_by_power",
        "trigger.aura_entry_attached_tap_power_damage",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn attached_entry_tap_and_power_damage_uses_the_attached_source() {
        let (ast, syntax, mechanic) = tap_and_power_damage();
        let AbilityAst::TriggeredEffects {
            trigger, effects, ..
        } = ast
        else {
            panic!("triggered effects");
        };
        assert_eq!(trigger.event, crate::TriggerEventKind::ZoneChange);
        assert_eq!(trigger.to_zone, Some(AbilityZone::Battlefield));
        assert_eq!(trigger.subject, crate::TriggerSubject::Source);
        assert_eq!(
            trigger.controller_scope,
            crate::TriggerControllerScope::SourceController
        );
        assert!(matches!(
            effects.as_slice(),
            [
                EffectSpec::SetTapped {
                    tapped: true,
                    recipient: EffectRecipient::AttachedObject
                },
                EffectSpec::Primitive(crate::EffectPrimitive::AttachedObjectDamage {
                    amount: crate::NumberExpr::Variable(crate::NumberVariable::Star),
                    recipient: EffectRecipient::AbilityController,
                })
            ]
        ));
        assert_eq!(
            syntax,
            "trigger.aura_enters_tap_attached_and_damage_by_power"
        );
        assert_eq!(mechanic, "trigger.aura_entry_attached_tap_power_damage");

        let program = crate::compiler_damage_attached_source::power_damage();
        assert_eq!(program.kind, ProgramKind::TriggerResolution);
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::Capture { capture_tag: vizier_rules::DAMAGE_SOURCE_CAPTURE, value }
                if *value == program.parameters[0]
        )));
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::Query {
                kind: QueryKind::ObjectPower,
                ..
            }
        )));
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs,
            } if inputs[0] == program.parameters[1]
        )));

        let composed = crate::compiler_damage_attached_source::lower_composed_effects(&[
            EffectSpec::SetTapped {
                tapped: true,
                recipient: EffectRecipient::AttachedObject,
            },
            EffectSpec::Primitive(crate::EffectPrimitive::AttachedObjectDamage {
                amount: crate::NumberExpr::Variable(crate::NumberVariable::Star),
                recipient: EffectRecipient::AbilityController,
            }),
        ])
        .expect("entry tap plus attached power damage");
        assert!(composed.operations.iter().any(|operation| matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::SetObjectTapped,
                inputs,
                ..
            } if inputs[0] == Register::new(6, ValueType::Target)
        )));
        assert!(composed.operations.iter().any(|operation| matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs,
            } if inputs[0] == Register::new(1, ValueType::Player)
        )));
        assert!(
            crate::compiler_damage_attached_source::lower_composed_effects(&[
                EffectSpec::Primitive(crate::EffectPrimitive::AttachedObjectDamage {
                    amount: crate::NumberExpr::Variable(crate::NumberVariable::Star),
                    recipient: EffectRecipient::AbilityController,
                }),
                EffectSpec::SetTapped {
                    tapped: true,
                    recipient: EffectRecipient::AttachedObject,
                },
            ])
            .is_none()
        );
    }

    pub(crate) fn bind_the_monster_compiles_entry_damage_and_untap_restriction() {
        let ruleset = crate::default_ruleset().expect("default ruleset");
        let source = r#"{"oracle_id":"8d1a3935-8a8c-4754-b474-189611188bc5","name":"Bind the Monster","layout":"normal","mana_cost":"{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nWhen this Aura enters, tap enchanted creature. It deals damage to you equal to its power.\nEnchanted creature doesn't untap during its controller's untap step.","keywords":["Enchant"]}"#;
        let compiled = crate::compile_oracle_fixture(source, &ruleset)
            .unwrap_or_else(|error| panic!("Bind the Monster should compile: {error:?}"));
        assert_eq!(compiled.abilities.len(), 3);
        let compiled = vec![compiled];
        let evidence = crate::draft_evidence(&compiled).expect("Bind the Monster evidence");
        let artifact = crate::compile_oracle_fixture_artifact(source, &evidence)
            .expect("Bind the Monster artifact");
        let pack = crate::load_cardpack(&artifact).expect("Bind the Monster cardpack");
        let card = &pack.catalog.cards[0];
        for face in &card.faces {
            let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
                .render_face(card.id, *face);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert!(
                report
                    .plain_text(&pack.catalog)
                    .expect("plain rules text")
                    .contains("It deals damage to you equal to its power.")
            );
        }
    }
}
