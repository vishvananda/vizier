//! Gift binds the casting election, delivery, and spell or entry program.

use oracle_ir_grammar::model::ir;
use vizier_content_magic::GiftKind;

use crate::{
    AbilityAst, EffectCondition, EffectRecipient, EffectSpec, NumberExpr, TargetSpecPredicate,
};

use super::{Lowered, Source, single_operation, without_presentation};

pub(in crate::compiler::oracle_grammar) struct Gift<'a> {
    pub(in crate::compiler::oracle_grammar) kind: GiftKind,
    original: &'a ir::Ability,
    promised: Option<&'a ir::Ability>,
    unpromised: Option<&'a ir::Ability>,
}

impl<'a> Gift<'a> {
    pub(in crate::compiler::oracle_grammar) fn from_ast(ability: &'a ir::Ability) -> Option<Self> {
        let ir::Ability::Gift {
            gift,
            promised,
            unpromised,
        } = without_presentation(ability)
        else {
            return None;
        };
        let [delivery] = gift.as_slice() else {
            return None;
        };
        let kind = match single_operation(delivery)? {
            ir::Operation::Draw {
                players: ir::PlayerSet::One(ir::PlayerRef::GiftedPlayer),
                amount: ir::Expr::Constant(1),
            } => GiftKind::Card,
            ir::Operation::Keyword {
                actor: ir::PlayerSet::One(ir::PlayerRef::GiftedPlayer),
                action: ir::KeywordAction::TakeExtraTurn { times: None },
            } => GiftKind::ExtraTurn,
            operation => {
                let (ir::PlayerSet::One(ir::PlayerRef::GiftedPlayer), batch, tapped) =
                    super::tokens::batch(operation)?
                else {
                    return None;
                };
                let ir::TokenSpec {
                    amount: ir::Expr::Constant(1),
                    words: ir::TokenWords::Rules,
                    recipe: ir::TokenRecipe::Defined(definition),
                } = batch
                else {
                    return None;
                };
                match (super::tokens::predefined(definition), tapped) {
                    (Some((_, super::tokens::Recipe::Food)), false) => GiftKind::Food,
                    (Some((_, super::tokens::Recipe::Treasure)), false) => GiftKind::Treasure,
                    _ => creature_gift(definition, tapped)?,
                }
            }
        };
        Some(Self {
            kind,
            original: ability,
            promised: promised.as_deref(),
            unpromised: unpromised.as_deref(),
        })
    }

    pub(in crate::compiler::oracle_grammar) fn has_ordered_phase(&self) -> bool {
        super::gift_phase::classify(self.original).is_some()
    }

    pub(in crate::compiler::oracle_grammar) fn spell(&self, source: Source<'_>) -> Option<Lowered> {
        if let Some(mut ast) = super::gift_phase::authored(self.original) {
            let named = source
                .text
                .lines()
                .any(|line| line == format!("Exile {}.", source.name));
            if !named && !source.text.lines().any(|line| line == "Exile this spell.") {
                return None;
            }
            let AbilityAst::SpellEffects(spell) = &mut ast else {
                return None;
            };
            spell
                .effects
                .insert(0, crate::compiler_gift::gift_effect(self.kind));
            return Some((
                ast,
                if named {
                    "spell.ordered_gift_phase_named"
                } else {
                    "spell.ordered_gift_phase"
                },
                "object.create_token",
            ));
        }
        let promised_spell = without_presentation(self.promised?);
        let unpromised_spell = without_presentation(self.unpromised?);
        let ir::Ability::Spell {
            announcement: promised,
            body: paid,
        } = promised_spell
        else {
            return None;
        };
        let ir::Ability::Spell {
            announcement: unpromised,
            body: unpaid,
        } = unpromised_spell
        else {
            return None;
        };
        if let Some(modes) = &unpromised.modes {
            if serde_json::to_vec(promised_spell).ok()?
                != serde_json::to_vec(unpromised_spell).ok()?
            {
                return None;
            }
            return super::modal::spell(unpromised, modes, unpaid, false, source);
        }
        if promised.modes.is_some() {
            return None;
        }
        let (paid_base, paid_rider) = spell_parts(paid)?;
        let (unpaid_base, unpaid_rider) = spell_parts(unpaid)?;
        let (AbilityAst::SpellEffects(mut base), syntax, mechanic) =
            lower_spell(unpromised, unpaid_base, source)?
        else {
            return None;
        };
        let (AbilityAst::SpellEffects(other), _, _) = lower_spell(promised, paid_base, source)?
        else {
            return None;
        };

        match (paid_rider, unpaid_rider) {
            (None, None) if base == other => {}
            (None, None) => {
                let [target] = base.targets.as_mut_slice() else {
                    return None;
                };
                if target.predicate
                    != TargetSpecPredicate::SpellType(crate::PermanentType::Creature)
                    || base.effects != [EffectSpec::CounterTarget(crate::EffectRecipient::Target)]
                {
                    return None;
                }
                target.predicate = TargetSpecPredicate::Spell;
                if base != other {
                    return None;
                }
                base.targets[0].predicate =
                    TargetSpecPredicate::GiftConditionalSpellTypes(vec!["Creature".to_owned()]);
            }
            (Some(effect), None) if base == other => base.effects.push(conditional(effect, true)),
            (None, Some(effect)) if base == other => base.effects.push(conditional(effect, false)),
            _ => return None,
        }
        Some((AbilityAst::SpellEffects(base), syntax, mechanic))
    }

    pub(in crate::compiler::oracle_grammar) fn entry(&self) -> Option<Lowered> {
        if self.promised.is_some() || self.unpromised.is_some() {
            return None;
        }
        let mut ast = crate::compiler_triggers::source_zone_change_effect_ast(
            None,
            Some(crate::AbilityZone::Battlefield),
            crate::compiler_gift::gift_effect(self.kind),
        );
        let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
            return None;
        };
        trigger.intervening_condition = Some(crate::TriggerConditionSpec::SourceGiftPromised);
        Some((ast, "trigger.gift_entry", "trigger.gift_entry"))
    }
}

fn creature_gift(definition: &ir::TokenDefinition, tapped: bool) -> Option<GiftKind> {
    let kind = if tapped {
        GiftKind::TappedFish
    } else {
        GiftKind::Octopus
    };
    let EffectSpec::Gift {
        token: Some(expected),
        ..
    } = crate::compiler_gift::gift_effect(kind)
    else {
        return None;
    };
    (super::tokens::creature(definition, None)? == expected).then_some(kind)
}

fn lower_spell(
    announcement: &ir::Announcement,
    instructions: &[ir::Instruction],
    source: Source<'_>,
) -> Option<Lowered> {
    super::spell_program::lower(
        announcement,
        &ir::Program {
            instructions: instructions.to_vec(),
        },
        false,
        source,
    )
}

fn spell_parts(program: &ir::Program) -> Option<(&[ir::Instruction], Option<EffectSpec>)> {
    let (ir::Instruction::Effect { operation, .. }, base) = program.instructions.split_last()?
    else {
        return None;
    };
    if base.is_empty() {
        return Some((&program.instructions, None));
    }
    let effect = match operation {
        ir::Operation::LoseLife {
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            amount: ir::Expr::Constant(amount),
        } if u32::try_from(*amount).is_ok() => EffectSpec::LoseLife {
            amount: NumberExpr::Constant(*amount),
            recipient: EffectRecipient::AbilityController,
        },
        ir::Operation::CreateContinuousEffect {
            source: ir::ObjectRef::Source,
            affected: ir::EffectSubjects::Players(ir::PlayerSet::All),
            changes,
            duration: ir::Duration::EndOfTurn,
            evaluation: ir::EffectEvaluation::LiveObjects,
        } if matches!(
            changes.as_slice(),
            [ir::Change::PlayerRule(ir::PlayerRule::Prohibit(
                ir::PlayerAction::CastSpell {
                    filter: ir::ObjectFilter::Any,
                    from: None
                }
            ))]
        ) =>
        {
            EffectSpec::StaticEffectDiscardMayTopdeck(
                crate::StaticRuleEffect::PlayersCantCastSpells,
            )
        }
        _ => return None,
    };
    Some((base, Some(effect)))
}

fn conditional(effect: EffectSpec, promised: bool) -> EffectSpec {
    let condition = EffectCondition::GiftWasPromised;
    EffectSpec::Conditional {
        condition: if promised {
            condition
        } else {
            EffectCondition::Not(Box::new(condition))
        },
        effect: Box::new(effect),
        otherwise: None,
    }
}

pub(super) fn entry_rider(
    event: &ir::EventSpec,
    announcement: &ir::Announcement,
    body: &ir::Program,
    equipment: bool,
) -> Option<Lowered> {
    use ir::{ObjectFilter as Filter, PlayerRef::AbilityController, PlayerSet::OpponentsOf};

    if let Some((mut ast, syntax, capability)) =
        super::entry_target::lower(event, announcement, body, equipment)
        && capability == "attachment.source_enters_attach_target_creature_you_control"
    {
        let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
            return None;
        };
        trigger.intervening_condition = Some(crate::TriggerConditionSpec::SourceGiftPromised);
        return Some((ast, syntax, capability));
    }
    let ir::Operation::Destroy {
        objects,
        regeneration: true,
    } = single_operation(body)?
    else {
        return None;
    };
    let target = super::single_target(announcement)?;
    if !super::first_target(objects)
        || !super::target_domain(
            target,
            &ir::ObjectKind::Permanent,
            ir::EventZone::Battlefield,
        )
    {
        return None;
    }
    let Filter::AllOf(filters) = &target.filter else {
        return None;
    };
    let ([Filter::ControlledBy(OpponentsOf(AbilityController)), types]
    | [types, Filter::ControlledBy(OpponentsOf(AbilityController))]) = filters.as_slice()
    else {
        return None;
    };
    let (mut ast, _, _) = crate::compiler_triggers::entry_destroy::entry_destroy(
        TargetSpecPredicate::OpponentPermanentTypes(
            super::target_move::permanent_type_alternatives(types)?,
        ),
    );
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
        return None;
    };
    trigger.intervening_condition = Some(crate::TriggerConditionSpec::SourceGiftPromised);
    Some((ast, "trigger.source_enters_draw", "zone.destroy"))
}

#[cfg(test)]
mod octomancer_source_tests {
    use super::*;

    #[test]
    fn pinned_octomancer_gift_is_exactly_an_untapped_eight_eight_octopus() {
        let face: serde_json::Value =
            serde_json::from_str(include_str!("testdata/octomancer-v240-face.json")).unwrap();
        assert_eq!(face["schema_version"], 240);
        assert_eq!(
            face["identity"]["provider_id"],
            "1cf7e5a0-cc8f-4bf7-9767-2f3bcae26339"
        );
        let abilities = face["readings"][0]["card"]["abilities"].as_array().unwrap();
        let gift: ir::Ability = serde_json::from_value(abilities[0].clone()).unwrap();
        assert_eq!(Gift::from_ast(&gift).unwrap().kind, GiftKind::Octopus);
        let mut changed = abilities[0].clone();
        changed["args"]["ability"]["args"]["gift"][0]["instructions"][0]["args"]["operation"]["args"]
            ["tokens"][0]["recipe"]["Defined"]["power_toughness"][0]["args"] = 7.into();
        let changed: ir::Ability = serde_json::from_value(changed).unwrap();
        assert!(Gift::from_ast(&changed).is_none());
    }
}
