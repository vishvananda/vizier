//! Domain is an ability word. Its rule is the distinct basic-land-type count;
//! the sentence after the dash determines the effect that consumes that count.

use std::collections::BTreeSet;
use vizier_core::CanonicalHasher;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    QueryKind, Register, ValueType,
};

use crate::ability_spec::{BasicLandTypeScaledEffect, TargetSpecPredicate, one, spell_effects};
use crate::{AbilityAst, EffectRecipient, EffectSpec};

pub(super) fn life_gain(per_type: i64) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            Vec::new(),
            vec![EffectSpec::BasicLandTypeScaled {
                recipient: EffectRecipient::AbilityController,
                effect: BasicLandTypeScaledEffect::LifeGain { per_type },
            }],
            None,
        ),
        "spell.domain_life_gain",
        "domain.basic_land_type_life_gain",
    )
}

pub(super) fn target_draw() -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            vec![one(TargetSpecPredicate::Player)],
            vec![EffectSpec::BasicLandTypeScaled {
                recipient: EffectRecipient::Target,
                effect: BasicLandTypeScaledEffect::DrawCards { per_type: 1 },
            }],
            None,
        ),
        "spell.domain_target_draw",
        "domain.basic_land_type_draw",
    )
}

pub(super) fn source_power_toughness(
    power: i64,
    toughness: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::DistinctLandTypePowerToughness {
            power,
            toughness,
            selector: crate::compiler_count_scaled::source_creature_selector(),
        }),
        "static.domain_power_toughness",
        "domain.basic_land_type_power_toughness",
    )
}

pub(super) fn lower_player_effect(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::BasicLandTypeScaled { recipient, effect } = effect else {
        return None;
    };
    let (proposal, per_type) = match effect {
        BasicLandTypeScaledEffect::LifeGain { per_type } => (ProposalKind::LifeChange, *per_type),
        BasicLandTypeScaledEffect::DrawCards { per_type } => (ProposalKind::Draw, *per_type),
    };
    let player = Register::new(0, ValueType::Player);
    let count = Register::new(1, ValueType::Int);
    let multiplier = Register::new(2, ValueType::Int);
    let amount = Register::new(3, ValueType::Int);
    let mut parameters = vec![player];
    let mut operations = Vec::new();
    let mut required_capabilities = BTreeSet::from([
        Capability::StateQuery,
        match proposal {
            ProposalKind::LifeChange => Capability::LifeChangeProposal,
            ProposalKind::Draw => Capability::DrawProposal,
            _ => unreachable!(),
        },
    ]);
    match recipient {
        EffectRecipient::Target => {
            required_capabilities.insert(Capability::TargetValidation);
            operations.push(Operation::ValidateTarget {
                target: player,
                target_spec: 1,
            });
        }
        EffectRecipient::AbilityController => {
            parameters.push(Register::new(4, ValueType::Ability));
        }
        _ => return None,
    }
    operations.extend([
        Operation::Query {
            out: count,
            kind: QueryKind::ControlledBasicLandTypeCount,
            inputs: vec![player],
        },
        Operation::ConstInt {
            out: multiplier,
            value: per_type,
        },
        Operation::CheckedMultiply {
            out: amount,
            left: count,
            right: multiplier,
        },
        Operation::ProposeEvent {
            kind: proposal,
            inputs: vec![player, amount],
        },
        Operation::Return,
    ]);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters,
        captures: Vec::new(),
        required_capabilities,
        operations,
    })
}

pub(super) fn hash_effect(hash: &mut CanonicalHasher, effect: &EffectSpec) -> bool {
    match effect {
        EffectSpec::BasicLandTypeScaled { recipient, effect } => {
            hash.extended_tag(crate::semantic_tag::players::EFFECT_BASIC_LAND_TYPE_SCALED);
            hash.tag(match recipient {
                EffectRecipient::AbilityController => 1,
                EffectRecipient::Target => 2,
                _ => return false,
            });
            match effect {
                BasicLandTypeScaledEffect::LifeGain { per_type } => {
                    hash.tag(crate::semantic_tag::players::BASIC_LAND_TYPE_LIFE_GAIN_BRANCH);
                    hash.i64(*per_type);
                }
                BasicLandTypeScaledEffect::DrawCards { per_type } => {
                    hash.tag(crate::semantic_tag::players::BASIC_LAND_TYPE_DRAW_BRANCH);
                    hash.i64(*per_type);
                }
            }
        }
        EffectSpec::DistinctLandTypePowerToughness {
            power,
            toughness,
            selector,
        } => {
            hash.extended_tag(
                crate::semantic_tag::continuous::EFFECT_BASIC_LAND_TYPE_POWER_TOUGHNESS,
            );
            hash.i64(*power);
            hash.i64(*toughness);
            crate::hash::hash_static_selector(hash, selector);
        }
        _ => return false,
    }
    true
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::{
        ReminderPolicy, RulesTextRenderer, build_catalog, default_ruleset, ruleset_for_cards,
    };

    pub(crate) fn domain_variants_compile_and_render_from_typed_effects() {
        let ruleset = default_ruleset().expect("ruleset");
        let variants = [
            (
                "Sorcery",
                "Domain — You gain 2 life for each basic land type among lands you control.",
                None,
            ),
            (
                "Creature — Scout",
                "Domain — This creature gets +1/+0 for each basic land type among lands you control.",
                Some((0, 2)),
            ),
            (
                "Creature — Giant",
                "Domain — This creature gets +1/+1 for each basic land type among lands you control.",
                Some((1, 3)),
            ),
            (
                "Sorcery",
                "Domain — Target player draws a card for each basic land type among lands they control.",
                None,
            ),
        ];
        for (index, (kind, oracle, stats)) in variants.into_iter().enumerate() {
            let mut source = serde_json::json!({
                "oracle_id": format!("00000000-0000-4000-8000-{:012x}", index + 2000),
                "name": format!("Generic Domain {index}"), "layout": "normal",
                "mana_cost": "{2}{G}", "type_line": kind,
                "oracle_text": oracle, "keywords": ["Domain"]
            });
            if let Some((power, toughness)) = stats {
                source["power"] = power.to_string().into();
                source["toughness"] = toughness.to_string().into();
            }
            let compiled = crate::compile_oracle_fixture(&source.to_string(), &ruleset)
                .expect("domain compiles");
            let linked =
                ruleset_for_cards(&ruleset, std::slice::from_ref(&compiled)).expect("linked");
            let catalog = build_catalog(vec![compiled], &linked).expect("catalog");
            let report = RulesTextRenderer::new(&catalog, ReminderPolicy::None)
                .render_card(catalog.cards[0].id);
            assert!(report.is_complete(), "{:?}", report.errors);
            assert_eq!(report.plain_text(&catalog).expect("text"), oracle);
        }
    }
}
