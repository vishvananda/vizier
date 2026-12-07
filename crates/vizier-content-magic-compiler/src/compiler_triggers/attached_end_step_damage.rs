use crate::{
    AbilityAst, EffectSpec, SourceTapCondition, TriggerControllerScope, TriggerEffect,
    TriggerEventKind, TriggerPlayer, TriggerSpec, TriggerStep, TriggerSubject,
};

pub(crate) fn artifact_damage(amount: i64) -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::End,
        TriggerControllerScope::SourceController,
        SourceTapCondition::Any,
    );
    trigger.subject = TriggerSubject::AttachedObject;
    (
        crate::ability_spec::trigger_ast(
            trigger,
            vec![EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::DealDamage {
                    player: TriggerPlayer::SubjectController,
                    amount,
                },
            }],
        ),
        "trigger.your_end_step_attached_artifact_controller_damage",
        "trigger.end_step_attached_controller_damage",
    )
}

#[cfg(test)]
pub(crate) mod artifact_tests {
    use crate::{
        AbilityAst, EffectSpec, TriggerControllerScope, TriggerEffect, TriggerPlayer, TriggerStep,
        TriggerSubject,
    };

    pub(crate) fn your_end_step_damages_the_attached_artifacts_controller() {
        let (ast, _, _) = super::artifact_damage(2);
        let AbilityAst::TriggeredEffects {
            trigger, effects, ..
        } = ast
        else {
            panic!("triggered ability");
        };
        assert_eq!(trigger.step, Some(TriggerStep::End));
        assert_eq!(
            trigger.controller_scope,
            TriggerControllerScope::SourceController
        );
        assert_eq!(trigger.subject, TriggerSubject::AttachedObject);
        assert!(matches!(
            effects.as_slice(),
            [EffectSpec::TriggerPlayerChange {
                effect: TriggerEffect::DealDamage {
                    player: TriggerPlayer::SubjectController,
                    amount: 2,
                }
            }]
        ));
    }
}

pub(crate) fn damage_unless_attacked(amount: i64) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event: TriggerEventKind::StepOrPhase,
                step: Some(TriggerStep::End),
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::AttachedController,
                exclude_source: false,
                subject: TriggerSubject::AttachedObject,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![EffectSpec::Conditional {
                condition: crate::EffectCondition::ObjectDidNotAttackThisTurn,
                effect: Box::new(EffectSpec::TriggerPlayerChange {
                    effect: TriggerEffect::DealDamage {
                        player: TriggerPlayer::ActivePlayer,
                        amount,
                    },
                }),
                otherwise: None,
            }],
        ),
        "trigger.attached_controller_end_step_damage_if_no_attack",
        "trigger.attached_end_step_damage_unless_attacked",
    )
}

/// A resolution-only history condition retains both the observed player and object.
pub(crate) fn lower(spec: &crate::AbilitySpec) -> Option<vizier_rules::Program> {
    use vizier_content_magic::attached_destroy_damage_program::{
        destroy_subject_if_it_did_not_attack, if_subject_did_not_attack,
    };
    use vizier_rules::{ProposalKind, Register, ValueType};
    let trigger = spec.trigger.as_ref()?;
    if spec.kind != crate::AbilityKind::Triggered
        || !spec.targets.is_empty()
        || trigger.subject != TriggerSubject::AttachedObject
        || trigger.event != TriggerEventKind::StepOrPhase
    {
        return None;
    }
    let [
        EffectSpec::Conditional {
            condition: crate::EffectCondition::ObjectDidNotAttackThisTurn,
            effect,
            otherwise: None,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    match effect.as_ref() {
        EffectSpec::TriggerPlayerChange {
            effect:
                TriggerEffect::DealDamage {
                    player: TriggerPlayer::ActivePlayer,
                    amount,
                },
        } => {
            let program = crate::compiler_effects::attached_player_effect_trigger(
                *amount,
                ProposalKind::Damage,
            );
            let subject = program.parameters[1];
            Some(if_subject_did_not_attack(
                program,
                subject,
                Register::new(3, ValueType::Bool),
            ))
        }
        EffectSpec::DestroyObject {
            recipient: crate::EffectRecipient::AttachedObject,
            regeneration_allowed: true,
        } => Some(destroy_subject_if_it_did_not_attack()),
        _ => None,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{AbilityAst, EffectSpec, TriggerEffect, TriggerPlayer};

    pub(crate) fn attached_creature_end_step_damage_compiles_and_renders() {
        let text = "Enchant creature\nAt the beginning of the end step of enchanted creature's controller, this Aura deals 2 damage to that player unless that creature attacked this turn.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000f714",
            "name": "Generic End Step Damage Aura",
            "layout": "normal",
            "mana_cost": "{B}{B}",
            "type_line": "Enchantment — Aura",
            "oracle_text": text,
            "keywords": ["Enchant"]
        })
        .to_string();
        let ruleset = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_oracle_fixture(&source, &ruleset).expect("compile Aura");
        assert!(matches!(
            compiled.abilities.last().map(|ability| &ability.ast),
            Some(AbilityAst::TriggeredEffects { trigger, effects, .. })
                if trigger.controller_scope == crate::TriggerControllerScope::AttachedController
                    && trigger.subject == crate::TriggerSubject::AttachedObject
                    && trigger.intervening_condition.is_none()
                    && matches!(effects.as_slice(), [EffectSpec::Conditional {
                        condition: crate::EffectCondition::ObjectDidNotAttackThisTurn,
                        effect,
                        otherwise: None,
                    }] if **effect == EffectSpec::TriggerPlayerChange {
                        effect: TriggerEffect::DealDamage { player: TriggerPlayer::ActivePlayer, amount: 2 }
                    })
        ));
        let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
        let artifact =
            crate::compile_oracle_fixture_artifact(&source, &evidence).expect("artifact");
        let pack = crate::load_cardpack(&artifact).expect("decode");
        let rendered = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
            .render_card(pack.catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(
            rendered.plain_text(&pack.catalog).expect("rules text"),
            text
        );
    }
}
