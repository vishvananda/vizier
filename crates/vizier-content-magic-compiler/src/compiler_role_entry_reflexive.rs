//! Optional mana payment and a separate reflexive attached-token instruction.
use crate::{AbilityAst, AbilityZone, ResolutionPaymentCostSpec, ResolutionPaymentSpec};

pub(crate) fn entry_payment(
    cost: crate::ManaCostExpr,
    spell: crate::SpellEffectSpec,
    syntax: &'static str,
    mechanic: &'static str,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let [effect] = spell.effects.as_slice() else {
        return None;
    };
    let mut followup =
        crate::compiler_triggers::source_zone_change_effect_ast(None, None, effect.clone());
    if let AbilityAst::TriggeredEffects {
        targets, trigger, ..
    } = &mut followup
    {
        *targets = spell.targets;
        trigger.event = crate::TriggerEventKind::Reflexive;
        trigger.subject = crate::TriggerSubject::Any;
    }
    let mut ast = crate::compiler_triggers::source_zone_change_effect_ast(
        None,
        Some(AbilityZone::Battlefield),
        effect.clone(),
    );
    if let AbilityAst::TriggeredEffects {
        trigger, effects, ..
    } = &mut ast
    {
        effects.clear();
        trigger.resolution_payment = Some(ResolutionPaymentSpec {
            cost: ResolutionPaymentCostSpec::FixedReflexive {
                cost,
                reflexive: crate::compiler_collect_evidence::ReflexiveSpec {
                    ordinal: 0,
                    ability: Box::new(followup),
                    syntax,
                    mechanic,
                },
            },
            payer: crate::TriggerPlayer::AbilityController,
            effect_on: crate::ResolutionPaymentOutcome::Paid,
            repetition: crate::ResolutionPaymentRepetition::Once,
            preparation_effects: Vec::new(),
            alternate_effects: Vec::new(),
        });
    }
    Some((
        ast,
        "trigger.entry_reflexive_role",
        "object.entry_reflexive_role",
    ))
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn role_creation_activation_death_and_reflexive_mana_round_trip() {
        for text in [
            "{1}, Sacrifice this creature: Create a Young Hero Role token attached to another target creature.",
            "When this creature dies, create a Young Hero Role token attached to up to one target creature you control.",
            "When this creature enters, you may pay {1}. When you do, create a Young Hero Role token attached to target creature you control.",
        ] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000009902",
                "name": "Generic Role Creature", "layout": "normal", "type_line": "Creature",
                "power": "2", "toughness": "2", "oracle_text": text,
            })
            .to_string();
            crate::compiler::assert_packet_artifact_round_trip(&source);
            let compiled =
                crate::compile_oracle_fixture(&source, &crate::default_ruleset().unwrap()).unwrap();
            let evidence = crate::draft_evidence(&[compiled]).unwrap();
            let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
            let pack = crate::load_cardpack(&bytes).unwrap();
            let report = crate::RulesTextRenderer::new(&pack.catalog, crate::ReminderPolicy::None)
                .render_card(pack.catalog.cards[0].id);
            assert!(report.errors.is_empty(), "{text}: {:?}", report.errors);
            assert_eq!(report.plain_text(&pack.catalog).unwrap(), text);
        }
    }
}
