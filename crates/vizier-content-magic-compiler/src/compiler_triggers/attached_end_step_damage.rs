use crate::{EffectSpec, TriggerEffect, TriggerEventKind, TriggerPlayer, TriggerSubject};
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
        let current = compiled.abilities.last().unwrap();
        assert_eq!(
            current.trigger_captures.as_deref(),
            Some([crate::TriggerCapture::StepAttachedObject].as_slice())
        );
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
