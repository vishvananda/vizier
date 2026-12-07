//! Optional private hand selection when an Aura enters.

use crate::{AbilityAst, EffectSpec, TargetSpecPredicate};

pub(crate) fn look_and_optional_nonland_discard() -> Option<(AbilityAst, &'static str, &'static str)>
{
    let mut ability = super::source_entry_trigger_ast(
        None,
        None,
        vec![EffectSpec::Primitive(
            crate::EffectPrimitive::LookAtHandAndChooseDiscard {
                optional: true,
                count: crate::NumberExpr::Constant(1),
                player: crate::EffectRecipient::Target,
                chooser: crate::EffectRecipient::AbilityController,
                excluded_types: vec![crate::PermanentType::Land],
            },
        )],
    );
    let AbilityAst::TriggeredEffects { targets, .. } = &mut ability else {
        return None;
    };
    targets.push(crate::ability_spec::one(TargetSpecPredicate::Player));
    Some((
        ability,
        "trigger.aura_enters_optional_private_nonland_discard",
        "trigger.entry_optional_private_nonland_discard",
    ))
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn aura_entry_optional_nonland_discard_is_typed_and_targeted() {
        let (ability, _, mechanic) =
            super::look_and_optional_nonland_discard().expect("optional hand choice");
        let crate::AbilityAst::TriggeredEffects {
            trigger,
            targets,
            effects,
            ..
        } = ability
        else {
            panic!("triggered ability");
        };
        assert_eq!(trigger.event, crate::TriggerEventKind::ZoneChange);
        assert_eq!(trigger.subject, crate::TriggerSubject::Source);
        assert_eq!(trigger.to_zone, Some(crate::AbilityZone::Battlefield));
        assert_eq!(targets.len(), 1);
        assert_eq!(targets[0].predicate, crate::TargetSpecPredicate::Player);
        assert_eq!(
            effects,
            [crate::EffectSpec::Primitive(
                crate::EffectPrimitive::LookAtHandAndChooseDiscard {
                    optional: true,
                    count: crate::NumberExpr::Constant(1),
                    player: crate::EffectRecipient::Target,
                    chooser: crate::EffectRecipient::AbilityController,
                    excluded_types: vec![crate::PermanentType::Land],
                }
            )]
        );
        assert_eq!(mechanic, "trigger.entry_optional_private_nonland_discard");
    }

    pub(crate) fn private_optional_discard_artifact_and_rules_text_roundtrip() {
        let oracle = "Enchant creature\nWhen this Aura enters, look at target player's hand. You may choose a nonland card from it. That player discards that card.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-00000000fa31",
            "name": "Generic Private Choice Aura", "layout": "normal",
            "type_line": "Enchantment — Aura", "oracle_text": oracle, "keywords": ["Enchant"],
        })
        .to_string();
        let card =
            crate::compile_oracle_fixture(&source, &crate::default_ruleset().unwrap()).unwrap();
        let evidence = crate::draft_evidence(&[card]).unwrap();
        let bytes = crate::compile_oracle_fixture_artifact(&source, &evidence).unwrap();
        let loaded = crate::load_cardpack(&bytes).unwrap();
        assert_eq!(crate::encode_cardpack(&loaded).unwrap(), bytes);
        let report = crate::RulesTextRenderer::new(&loaded.catalog, crate::ReminderPolicy::None)
            .render_card(loaded.catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(report.plain_text(&loaded.catalog).unwrap(), oracle);
        let mut extra = loaded.catalog.clone();
        let id = extra
            .abilities
            .iter()
            .find(|ability| ability.trigger.is_some())
            .unwrap()
            .programs
            .resolution
            .unwrap();
        let program = &mut extra.programs[usize::try_from(id.index()).unwrap()];
        crate::compiler_triggers::render_test_support::append_life_change(program);
        vizier_rules::verify(program, loaded.ruleset.native_registry()).unwrap();
        let report = crate::RulesTextRenderer::new(&extra, crate::ReminderPolicy::None)
            .render_card(extra.cards[0].id);
        assert!(!report.is_complete(), "must not erase another effect");
    }
}
