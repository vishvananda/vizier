use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, DurationKind,
    IR_VERSION, Operation, Program, ProgramKind, Register, ValueType,
};

#[cfg(test)]
use crate::PermanentType;
use crate::{
    AbilityAst, EffectDuration, EffectRecipient, EffectSpec, ModeChoiceSpec, ModeSpec,
    ReplacementEffectSpec, TargetSpecPredicate,
};

const SYNTAX: &str = "activated.modal_attachment_destroy_or_destruction_replacement";
const MECHANIC: &str = "zone.destroy_or_destruction.remove_damage";

pub(crate) fn activated(
    activation: crate::ActivationSpec,
    destroy_target: TargetSpecPredicate,
    replacement_target: TargetSpecPredicate,
    duration: EffectDuration,
) -> (AbilityAst, &'static str, &'static str) {
    let destroy_effects = vec![EffectSpec::DestroyObject {
        recipient: EffectRecipient::Target,
        regeneration_allowed: true,
    }];
    let replacement_effects = vec![EffectSpec::ReplacementEffect(
        ReplacementEffectSpec::DestroyRemoveDamage {
            recipient: EffectRecipient::Target,
        },
    )];
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: Vec::new(),
            targets: vec![crate::ability_spec::one(destroy_target.clone())],
            mode_choice: Some(ModeChoiceSpec {
                allow_repetition: false,
                extension: crate::ModeChoiceExtension {
                    choose_on_resolution: false,
                    commander_both: false,
                    spree_costs: Vec::new(),
                    awaken: None,
                    cleave: None,
                    overload: None,
                    escalate: None,
                    entwine: None,
                },
                minimum: 1,
                maximum: 1,
                modes: vec![
                    ModeSpec {
                        targets: vec![crate::ability_spec::one(destroy_target)],
                        effects: destroy_effects.clone(),
                        duration: None,
                    },
                    ModeSpec {
                        targets: vec![crate::ability_spec::one(replacement_target)],
                        effects: replacement_effects,
                        duration: Some(duration),
                    },
                ],
            }),
            effects: destroy_effects,
            duration: None,
        },
        SYNTAX,
        MECHANIC,
    )
}

pub(super) fn lower_spec(spec: &crate::AbilitySpec) -> Option<Program> {
    if !matches!(
        spec.effects.as_slice(),
        [EffectSpec::ReplacementEffect(
            ReplacementEffectSpec::DestroyRemoveDamage {
                recipient: EffectRecipient::Target,
            },
        )]
    ) || spec.duration != Some(EffectDuration::UntilEndOfTurn)
    {
        return None;
    }
    let target = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let duration = Register::new(2, ValueType::Duration);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, ability],
        captures: vec![CaptureSpec {
            tag: vizier_content_magic::DESTRUCTION_REPLACEMENT_TARGET_CAPTURE,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        }],
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::CreateReplacementEffect),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Capture {
                capture_tag: vizier_content_magic::DESTRUCTION_REPLACEMENT_TARGET_CAPTURE,
                value: target,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateReplacementEffect,
                inputs: vec![ability, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXT: &str = "{2}: Choose one —\\n• Destroy target Aura attached to a land.\\n• The next time target land would be destroyed this turn, remove all damage marked on it instead.";

    fn card(id: u16, name: &str, text: &str) -> String {
        format!(
            r#"{{"oracle_id":"00000000-0000-4000-8000-{id:012}","name":"{name}","layout":"normal","mana_cost":"{{6}}","type_line":"Artifact","oracle_text":"{text}"}}"#,
        )
    }

    #[test]
    fn modal_destruction_replacement_compiles_without_source_identity() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for (id, name) in [(521, "Generic Pyramid"), (522, "Generic Obelisk")] {
            let compiled = crate::compile_oracle_fixture(&card(id, name, TEXT), &ruleset)
                .expect("generic modal destruction replacement");
            let [ability] = compiled.abilities.as_slice() else {
                panic!("one ability");
            };
            let choice = ability.spec.mode_choice.as_ref().expect("mode choice");
            let [destroy, replacement] = choice.modes.as_slice() else {
                panic!("two modes");
            };
            assert!(matches!(
                &destroy.targets[0].predicate,
                TargetSpecPredicate::PermanentAttachedToTypes {
                    required_subtypes,
                    attached_to_types,
                } if required_subtypes == &["Aura"]
                    && attached_to_types == &[PermanentType::Land]
            ));
            assert_eq!(destroy.duration, None);
            assert_eq!(replacement.duration, Some(EffectDuration::UntilEndOfTurn));
            assert!(matches!(
                vizier_content_magic::decode_created_replacement(&ability.modes[1].program),
                Some(vizier_content_magic::CreatedReplacement::DestructionRemoveDamage { .. })
            ));
        }
    }

    #[test]
    fn nearby_destruction_replacement_wording_fails_closed() {
        let changed = TEXT.replace("remove all damage", "remove one damage");
        assert!(
            crate::compile_oracle_fixture(
                &card(523, "Near Pyramid", &changed),
                &crate::default_ruleset().expect("ruleset"),
            )
            .is_err()
        );
    }

    #[test]
    fn modal_destruction_replacement_renders_from_typed_modes() {
        let base = crate::default_ruleset().expect("ruleset");
        let compiled = crate::compile_oracle_fixture(&card(524, "Generic Pyramid", TEXT), &base)
            .expect("modal destruction replacement");
        let ruleset = crate::ruleset_for_cards(&base, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &ruleset).expect("catalog");
        let report = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(report.is_complete(), "{:?}", report.errors);
        assert_eq!(
            report.plain_text(&catalog).expect("rules text"),
            TEXT.replace("\\n", "\n")
        );
    }
}
