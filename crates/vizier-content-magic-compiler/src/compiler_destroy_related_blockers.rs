use std::collections::BTreeSet;

use crate::{
    AbilityAst, AbilityKind, EffectRecipient, EffectSpec, ObjectSetFilter, RelatedObjectSetSelector,
};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

pub(crate) fn destroy_blockers(
    activation: crate::ActivationSpec,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::activated_effects(
            activation,
            Vec::new(),
            vec![EffectSpec::DestroyRelatedObjects {
                selector: RelatedObjectSetSelector {
                    subject: EffectRecipient::AttachedObject,
                    relation: crate::ObjectRelationKind::CurrentBlockers,
                    filters: vec![
                        ObjectSetFilter::WithCardType(crate::PermanentType::Creature),
                        ObjectSetFilter::WithoutSubtype("Wall".to_owned()),
                    ],
                },
                regeneration_allowed: true,
            }],
            None,
        ),
        "activated.destroy_nonwall_blockers_of_attached_creature",
        "combat.destroy_nonwall_blockers_of_attached_creature",
    )
}

pub(super) fn lower_effect(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    if !matches!(kind, AbilityKind::Activated) {
        return None;
    }
    let EffectSpec::DestroyRelatedObjects {
        selector,
        regeneration_allowed,
    } = effect
    else {
        return None;
    };
    if !matches!(
        selector.subject,
        EffectRecipient::Source | EffectRecipient::AttachedObject
    ) {
        return None;
    }
    let source = Register::new(0, ValueType::Object);
    let mut next = 1;
    let mut operations = Vec::new();
    let attachments = if selector.subject == EffectRecipient::AttachedObject {
        Some(crate::compiler_object_set::select_related_objects(
            &RelatedObjectSetSelector {
                subject: EffectRecipient::Source,
                relation: crate::ObjectRelationKind::Attachment,
                filters: Vec::new(),
            },
            source,
            &mut next,
            &mut operations,
        )?)
    } else {
        None
    };
    let subject = if attachments.is_some() {
        let member = Register::new(next, ValueType::Object);
        next += 1;
        member
    } else {
        source
    };
    let mut inner = Vec::new();
    let mut related = selector.clone();
    related.subject = EffectRecipient::Source;
    let objects = crate::compiler_object_set::select_related_objects(
        &related, subject, &mut next, &mut inner,
    )?;
    let allow_regeneration = Register::new(next, ValueType::Bool);
    inner.extend([
        Operation::ConstBool {
            out: allow_regeneration,
            value: *regeneration_allowed,
        },
        Operation::ApplyAction {
            kind: ActionKind::DestroyObjects,
            inputs: vec![objects, allow_regeneration],
            continuation_slot: None,
            item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ]);
    if let Some(collection) = attachments {
        operations.push(Operation::ForEach {
            collection,
            item: subject,
            maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            authority: vizier_rules::IterationAuthority::FiniteCollection,
            operations: inner,
        });
        operations.push(Operation::Return);
    } else {
        operations = inner;
    }
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::DestroyObjects),
        ]),
        operations,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use vizier_rules::{ActionKind, SelectorKind};

    pub(crate) fn compiles_the_complete_coils_of_the_medusa_oracle_card() {
        let source = r#"{"oracle_id":"02a8a4e6-2081-4903-81ad-96e5a949dff8","name":"Coils of the Medusa","layout":"normal","mana_cost":"{1}{B}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nEnchanted creature gets +1/-1.\nSacrifice this Aura: Destroy all non-Wall creatures blocking enchanted creature.","set":"WTH","collector_number":"65","keywords":["Enchant"]}"#;
        let compiled =
            crate::compile_json_line(source, &crate::default_ruleset().expect("ruleset"))
                .unwrap_or_else(|coverage| {
                    panic!("complete Coils card should compile: {coverage:?}")
                });
        assert_eq!(compiled.coverage.status, crate::CoverageStatus::Parsed);
        let ability = compiled
            .abilities
            .iter()
            .find(|ability| ability.spec.kind == AbilityKind::Activated)
            .expect("Coils activation");
        let activation = ability.spec.activation.as_ref().unwrap();
        assert_eq!(
            activation.source_disposition,
            crate::ActivationSourceDisposition::Sacrifice
        );
        assert!(ability.spec.targets.is_empty());
        assert_eq!(ability.spec.effects.len(), 1);
        let program = &ability.program;
        assert_eq!(program.kind, ProgramKind::Resolution);
        assert!(
            program
                .required_capabilities
                .contains(&Capability::CoreAction(ActionKind::DestroyObjects))
        );
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ForEach { operations, .. } if operations.iter().any(|operation| matches!(operation,
                Operation::Select { selector: SelectorKind::ObjectsInSetWithoutSubtype, .. }
            ))
        )));
        let ruleset = crate::ruleset_for_cards(
            &crate::default_ruleset().expect("ruleset"),
            std::slice::from_ref(&compiled),
        )
        .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &ruleset).expect("catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(
            report.is_complete(),
            "Coils rules text errors: {:?}",
            report.errors
        );
        assert_eq!(
            report.plain_text(&catalog).expect("rendered Coils text"),
            "Enchant creature\nEnchanted creature gets +1/-1.\nSacrifice this Aura: Destroy all non-Wall creatures blocking enchanted creature."
        );
        crate::validate_rules_text_coverage(&catalog).expect("rules text admission");
    }
}
