use crate::{AbilityKind, EffectRecipient, EffectSpec, PhasingReturn};
use vizier_rules::{ActionKind, Program, ProgramKind};

#[path = "compiler_phasing_attached.rs"]
pub(crate) mod attached;

pub(super) fn lower_effect(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    let (recipient, return_condition) = effect.phasing()?;
    let program_kind = if kind == AbilityKind::Triggered {
        ProgramKind::TriggerResolution
    } else {
        ProgramKind::Resolution
    };
    match (recipient, return_condition) {
        (crate::PhasingSubject::Individual(EffectRecipient::Target), PhasingReturn::NextUntap) => {
            Some(crate::compiler_effects::target_action_program(
                ActionKind::Phasing,
                program_kind,
            ))
        }
        (
            crate::PhasingSubject::Individual(EffectRecipient::AttachedObject),
            PhasingReturn::NextUntap,
        ) => {
            (kind == AbilityKind::Activated).then(attached::lower_attached_object_until_next_untap)
        }
        (
            crate::PhasingSubject::Individual(EffectRecipient::Target),
            PhasingReturn::SourceLeaves { phase_in_tapped },
        ) => Some(crate::compiler_effects::target_bool_action_program(
            ActionKind::PhaseOutUntilSourceLeaves,
            phase_in_tapped,
            program_kind,
        )),
        (
            crate::PhasingSubject::ControlledPermanents(crate::EffectPlayer::AbilityController),
            PhasingReturn::NextUntap,
        ) => Some(controlled_permanents_program(program_kind)),
        _ => None,
    }
}

fn controlled_permanents_program(kind: ProgramKind) -> Program {
    use vizier_rules::{Capability, Operation, Register, ValueType};
    let controller = Register::new(0, ValueType::Player);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind,
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: [Capability::CoreAction(
            ActionKind::PhaseOutControlledPermanents,
        )]
        .into(),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::PhaseOutControlledPermanents,
                inputs: vec![controller],
                continuation_slot: None,
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_entry_phasing_compiles_to_typed_action_and_renders_exactly() {
        let source = r#"{"oracle_id":"c753e9e3-9374-4e3c-8622-94576a8c1da3","name":"Oubliette","layout":"normal","mana_cost":"{1}{B}{B}","type_line":"Enchantment","oracle_text":"When this enchantment enters, target creature phases out until this enchantment leaves the battlefield. Tap that creature as it phases in this way. (Auras and Equipment phase out with it. While permanents are phased out, they're treated as though they don't exist.)"}"#;
        let base = crate::default_ruleset().expect("base ruleset");
        let source: crate::CardSource = serde_json::from_str(source).unwrap();
        let compiler = crate::OracleGrammarCompiler::shared().unwrap();
        let (path, result) = compiler.compile_with_path(&source, &base);
        assert_eq!(path, crate::oracle_node::CompilePath::Node, "{result:?}");
        let card = result.unwrap();
        let ability = &card.abilities[0];
        assert!(
            ability
                .program
                .operations
                .iter()
                .any(|op| matches!(op, vizier_rules::Operation::ConstBool { value: true, .. }))
        );
        assert!(ability.program.operations.iter().any(|op| matches!(
            op,
            vizier_rules::Operation::ApplyAction {
                kind: ActionKind::PhaseOutUntilSourceLeaves,
                ..
            }
        )));
        let ruleset =
            crate::ruleset_for_cards(&base, std::slice::from_ref(&card)).expect("linked ruleset");
        let catalog = crate::build_catalog(vec![card], &ruleset).expect("catalog");
        let program = catalog
            .program(
                catalog.abilities[0]
                    .programs
                    .resolution
                    .expect("resolution"),
            )
            .expect("phasing program");
        assert!(program.operations.iter().any(|operation| {
            matches!(
                operation,
                vizier_rules::Operation::ApplyAction {
                    kind: ActionKind::PhaseOutUntilSourceLeaves,
                    ..
                }
            )
        }));

        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id)
            .plain_text(&catalog)
            .expect("source-blind phasing text");
        assert_eq!(
            rendered,
            "When this enchantment enters, target creature phases out until this enchantment leaves the battlefield. Tap that creature as it phases in this way."
        );
    }
}
