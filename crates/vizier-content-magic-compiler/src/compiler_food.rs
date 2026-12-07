//! Food creation shares one typed token definition across spell and trigger wording.

use crate::ability_spec::{activated_effects, one, ordinary_activation, spell_effects};
use crate::{
    AbilityAst, AbilityZone, ActivationSourceDisposition, EffectPrimitive, EffectRecipient,
    EffectSpec, ManaCostExpr, ManaSymbol, NumberExpr, ResolutionNumberExpression,
    TargetSpecPredicate, TokenSpec,
};
use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProgramKind, ProposalKind, Register, ValueType,
};

pub(super) fn lower_destroy_then_create(spec: &crate::AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::DestroyObject {
            recipient: EffectRecipient::Target,
            regeneration_allowed,
        },
        EffectSpec::CreateToken {
            count: ResolutionNumberExpression::Constant(count),
            ..
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let valid_kind = match spec.kind {
        crate::AbilityKind::Spell => true,
        crate::AbilityKind::Triggered => spec.trigger.as_ref().is_some_and(|trigger| {
            trigger.observation_condition
                == Some(crate::TriggerObservationCondition::HauntedCreatureDies)
        }),
        _ => false,
    };
    (valid_kind && spec.targets.len() == 1).then_some(())?;
    let target = Register::new(0, ValueType::Target);
    let definition = Register::new(1, ValueType::Definition);
    let controller = Register::new(2, ValueType::Player);
    let boolean = Register::new(3, ValueType::Bool);
    let quantity = Register::new(4, ValueType::Int);
    let mut program = Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: if spec.kind == crate::AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: vec![target, definition, controller],
        captures: Vec::new(),
        required_capabilities: [
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::DestroyObject),
            Capability::CreateTokenProposal,
        ]
        .into_iter()
        .collect(),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstBool {
                out: boolean,
                value: *regeneration_allowed,
            },
            Operation::ApplyAction {
                kind: ActionKind::DestroyObject,
                inputs: vec![target, boolean],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ConstInt {
                out: quantity,
                value: *count,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CreateToken,
                inputs: vec![definition, controller, quantity],
            },
            Operation::Return,
        ],
    };
    if spec.kind == crate::AbilityKind::Triggered {
        crate::compiler_trigger_controller_binding::bind(&mut program, controller);
    }
    Some(program)
}

pub(super) fn token() -> TokenSpec {
    let mut activation = ordinary_activation(
        ManaCostExpr {
            symbols: vec![ManaSymbol::Generic(2)],
        },
        true,
    );
    activation.source_disposition = ActivationSourceDisposition::Sacrifice;
    let ability = activated_effects(
        activation,
        Vec::new(),
        vec![EffectSpec::Primitive(EffectPrimitive::LifeGain {
            amount: NumberExpr::Constant(3),
            recipient: EffectRecipient::AbilityController,
        })],
        None,
    );
    crate::compiler_token::artifact_token("Food", ability)
}

pub(crate) fn destroy_then_create_food(
    target: TargetSpecPredicate,
    regeneration_allowed: bool,
    effect: EffectSpec,
) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            vec![one(target)],
            vec![
                EffectSpec::DestroyObject {
                    recipient: EffectRecipient::Target,
                    regeneration_allowed,
                },
                effect,
            ],
            None,
        ),
        "spell.destroy_then_create_food",
        "object.create_food_after_destroy",
    )
}

pub(crate) fn destroy_then_create_creature_token(
    target: TargetSpecPredicate,
    effect: EffectSpec,
) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            vec![one(target)],
            vec![
                EffectSpec::DestroyObject {
                    recipient: EffectRecipient::Target,
                    regeneration_allowed: true,
                },
                effect,
            ],
            None,
        ),
        "spell.destroy_then_create_creature_token",
        "object.create_creature_token_after_destroy",
    )
}

pub(crate) fn zone_trigger(
    entry: bool,
    effect: EffectSpec,
) -> (AbilityAst, &'static str, &'static str) {
    let (from, to) = if entry {
        (None, AbilityZone::Battlefield)
    } else {
        (Some(AbilityZone::Battlefield), AbilityZone::Graveyard)
    };
    (
        crate::compiler_triggers::source_zone_change_effect_ast(from, Some(to), effect),
        "trigger.source_zone_change_create_food",
        "object.create_food_trigger",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::PermanentType;

    pub(crate) fn assert_food_contract() {
        food_is_a_typed_artifact_with_a_paid_sacrifice_ability();
        food_oracle_variants_compile_and_render_from_typed_token();
    }

    #[test]
    fn destroy_qualified_creature_then_create_flying_spirit_renders() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        let text = "Destroy target nonwhite, nonblack creature. Create a 1/1 white Spirit creature token with flying.";
        let source = serde_json::json!({
            "oracle_id": "00000000-0000-4000-8000-000000000556",
            "name": "Destroy Then Create Test",
            "layout": "normal",
            "type_line": "Instant",
            "mana_cost": "{2}{B}{B}",
            "oracle_text": text,
        });
        let compiled = crate::compile_json_line(&source.to_string(), &ruleset)
            .unwrap_or_else(|coverage| panic!("{text}: {:?}", coverage.diagnostics));
        let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
            .expect("linked ruleset");
        let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
        let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
            .render_card(catalog.cards[0].id);
        assert!(rendered.is_complete(), "{:?}", rendered.errors);
        assert_eq!(rendered.plain_text(&catalog).expect("typed text"), text);
    }

    fn food_is_a_typed_artifact_with_a_paid_sacrifice_ability() {
        let token = token();
        assert_eq!(token.permanent_types, [PermanentType::Artifact]);
        assert_eq!(token.subtypes, ["Food"]);
        assert!(
            matches!(token.abilities.as_slice(), [AbilityAst::ActivatedEffects { activation, effects, .. }]
            if activation.taps_source && activation.source_disposition == crate::ActivationSourceDisposition::Sacrifice
            && matches!(effects.as_slice(), [EffectSpec::Primitive(crate::EffectPrimitive::LifeGain { .. })]))
        );
    }

    fn food_oracle_variants_compile_and_render_from_typed_token() {
        let ruleset = crate::default_ruleset().expect("ruleset");
        for (type_line, text) in [
            ("Sorcery", "Create two Food tokens."),
            ("Instant", "Destroy target creature. Create a Food token."),
            (
                "Creature — Horror",
                "When this creature dies, create a Food token.",
            ),
            (
                "Creature — Wolf",
                "Trample\nWhen this creature enters, create a Food token.",
            ),
            (
                "Creature — Druid",
                "When this creature enters or dies, create a Food token.",
            ),
        ] {
            let source = serde_json::json!({
                "oracle_id": "00000000-0000-4000-8000-000000000555",
                "name": "Generic Food Source",
                "layout": "normal",
                "type_line": type_line,
                "mana_cost": "{2}{G}",
                "power": "3",
                "toughness": "2",
                "oracle_text": text,
                "keywords": if text.starts_with("Trample") { vec!["Trample", "Food"] } else { vec!["Food"] },
            });
            let compiled = crate::compile_json_line(&source.to_string(), &ruleset)
                .unwrap_or_else(|coverage| panic!("{text}: {:?}", coverage.diagnostics));
            assert!(
                compiled
                    .tokens
                    .iter()
                    .any(|token| token.spec.name == "Food"),
                "{text}"
            );
            let linked = crate::ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled))
                .expect("linked ruleset");
            let catalog = crate::build_catalog(vec![compiled], &linked).expect("catalog");
            let food = catalog
                .tokens
                .iter()
                .find(|token| {
                    catalog
                        .registries
                        .card_names
                        .get(token.name)
                        .is_some_and(|name| name.external_id == "Food")
                })
                .expect("linked Food token");
            assert!(
                food.power.is_none() && food.toughness.is_none(),
                "Food is an artifact, not a creature"
            );
            let rendered = crate::RulesTextRenderer::new(&catalog, crate::ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(rendered.is_complete(), "{text}: {:?}", rendered.errors);
            let plain = rendered.plain_text(&catalog).expect("typed rules text");
            assert!(plain.contains(text), "{text}: {plain}");
        }
    }
}
