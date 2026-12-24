//! Return an enchanted creature and its attached Auras at upkeep.

#[cfg(test)]
use crate::AbilityAst;
use crate::{
    AbilityKind, AbilitySpec, EffectSpec, TriggerControllerScope, TriggerEventKind, TriggerStep,
    TriggerSubject,
};
use vizier_rules::Program;

#[cfg(test)]
pub(crate) fn return_host_and_auras() -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        TriggerStep::Upkeep,
        TriggerControllerScope::SourceController,
        crate::SourceTapCondition::Any,
    );
    trigger.subject = TriggerSubject::AttachedObject;
    (
        crate::ability_spec::trigger_ast(
            trigger,
            vec![EffectSpec::AuraReturn(
                vizier_rules::AttachedAuraReturnKind::HostAndAllAurasToOwnerHands,
            )],
        ),
        "trigger.attached_upkeep_return_creature_and_auras",
        "trigger.attached_upkeep_return_creature_and_auras",
    )
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let trigger = spec.trigger.as_ref()?;
    let [EffectSpec::AuraReturn(vizier_rules::AttachedAuraReturnKind::HostAndAllAurasToOwnerHands)] =
        spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::AttachedObject
        || !spec.targets.is_empty()
        || spec.duration.is_some()
    {
        return None;
    }
    Some(vizier_content_magic::attached_upkeep_object_return::program())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use vizier_rules::{ActionKind, Operation, QueryKind};

    pub(crate) fn upkeep_return_reads_the_enchanted_object_and_returns_its_attached_auras() {
        let (ast, _, mechanic) = return_host_and_auras();
        assert_eq!(
            mechanic,
            "trigger.attached_upkeep_return_creature_and_auras"
        );
        let spec = AbilitySpec::from_ast(&ast);
        let program = lower(&spec).expect("typed attached object return");
        assert!(matches!(
            program.operations.as_slice(),
            [
                Operation::Query {
                    kind: QueryKind::AttachedObject,
                    ..
                },
                Operation::ConstInt { .. },
                Operation::ApplyAction {
                    kind: ActionKind::AuraReturn,
                    ..
                },
                Operation::Return,
            ]
        ));
    }

    pub(crate) fn generic_upkeep_return_aura_compiles_and_renders_without_identity() {
        let oracle = "Enchant creature\nAt the beginning of your upkeep, return enchanted creature and all Auras attached to that creature to their owners' hands.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000937",
            "name": "Generic Upkeep Aura Return",
            "layout": "normal",
            "type_line": "Enchantment — Aura",
            "oracle_text": oracle,
            "keywords": ["Enchant"],
        })
        .to_string();
        let compiled =
            crate::compile_oracle_fixture(&source, &crate::default_ruleset().expect("ruleset"))
                .expect("generic upkeep Aura return compiles");
        assert_eq!(
            compiled
                .abilities
                .iter()
                .find(|a| a.spec.trigger.is_some())
                .unwrap()
                .program,
            vizier_content_magic::attached_upkeep_object_return::program()
        );
        let evidence = crate::draft_evidence(&[compiled]).expect("evidence");
        let artifact =
            crate::compile_oracle_fixture_artifact(&source, &evidence).expect("cardpack");
        let catalog = crate::load_cardpack(&artifact)
            .expect("decoded cardpack")
            .catalog;
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .expect("rendered rules text");
        assert_eq!(rendered, oracle);
        for exclude_source in [false, true] {
            let mut changed = catalog.clone();
            let ability = changed
                .abilities
                .iter_mut()
                .find(|ability| ability.kind == crate::AbilityKind::Triggered)
                .unwrap();
            // Also exercise the semantic renderer independently of the
            // attributed display, which retains the printed words.
            ability.display = None;
            if exclude_source {
                ability.trigger.as_mut().unwrap().exclude_source = true;
            } else {
                ability.trigger.as_mut().unwrap().to_zone = Some(crate::AbilityZone::Graveyard);
            }
            assert!(
                !crate::RulesTextRenderer::new(&changed, crate::ReminderPolicy::None)
                    .render_card(changed.cards[0].id)
                    .is_complete()
            );
        }
    }
}
