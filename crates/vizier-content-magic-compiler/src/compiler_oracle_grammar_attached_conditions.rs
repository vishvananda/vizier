//! Lower conditions and both branches in the scope of the same attached object.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::ability_spec::static_effect_ast;
use crate::compiler::oracle_grammar::keywords;
use crate::compiler_static::attached_selector;
use crate::{EffectCondition, EffectSpec, PermanentType, StaticPermanentEffect};

use super::super::{
    Lowered, Source, attached_grants, aura, lower_ability, single_operation, tokens,
};

pub(super) fn lower(
    condition: &ir::Condition,
    then: &[ir::Ability],
    otherwise: &[ir::Ability],
    host: Option<aura::Host>,
    source: Source<'_>,
) -> Option<Vec<Lowered>> {
    use ir::{Ability, Change, EffectSubjects, ObjectFilter, ObjectSet, StaticKind};

    let ir::Condition::ObjectMatches { object, filter } = condition else {
        return None;
    };
    let [
        Ability::Static {
            kind: StaticKind::Ordinary,
            affected: EffectSubjects::Objects(ObjectSet::One(subject)),
            changes,
        },
    ] = then
    else {
        return None;
    };
    if !attached(object) || !attached(subject) {
        return None;
    }
    let host = host?;
    match (filter, changes.as_slice(), otherwise) {
        (ObjectFilter::CardType(kind), changes, [])
            if !host.player()
                && source
                    .clause?
                    .starts_with("As long as enchanted permanent is ") =>
        {
            Some(vec![host_type_condition(
                super::super::target_move::permanent_type(kind)?,
                changes,
                source,
            )?])
        }
        (ObjectFilter::Subtype(subtype), [Change::GrantAbility(granted)], [])
            if host.creature() =>
        {
            let mut selector = attached_selector(PermanentType::Creature);
            selector
                .subtypes
                .push(tokens::creature_subtype(subtype)?.to_owned());
            let quoted = attached_grants::quoted_ability(source.clause?)?;
            let grant = lower_ability(
                granted,
                false,
                None,
                Some(PermanentType::Creature),
                false,
                Source {
                    text: quoted,
                    clause: Some(quoted),
                    entry_choices: &[],
                    label: None,
                    has_unique_entry_number: false,
                    ..source
                },
            )?;
            Some(vec![
                crate::compiler_granted_ability::attached::grant_lowered(selector, grant)?,
            ])
        }
        (
            ObjectFilter::Not(excluded),
            [
                Change::AddCardType(CardType::Artifact),
                Change::AddCardType(CardType::Creature),
                Change::SetBasePowerToughness { power, toughness },
            ],
            [],
        ) if matches!(host, aura::Host::Artifact)
            && matches!(
                excluded.as_ref(),
                ObjectFilter::CardType(CardType::Creature)
            )
            && attached_mana_value(power.as_ref()?)
            && attached_mana_value(toughness.as_ref()?) =>
        {
            Some(vec![(
                static_effect_ast(EffectSpec::StaticAnimateNoncreatureArtifactManaValue {
                    selector: attached_selector(PermanentType::Artifact),
                    continues_until_end_of_turn_after_source_leaves: false,
                }),
                "static.animate_attached_noncreature_artifact_mana_value",
                "continuous.attached_noncreature_artifact_animation",
            )])
        }
        (
            ObjectFilter::CardType(CardType::Enchantment),
            [Change::GrantKeyword(keyword)],
            [replacement],
        ) if host.creature() && prevents_attached_damage(replacement) => {
            use crate::{
                StaticDamageCondition, StaticDamageOutcome, StaticDamageRecipient,
                StaticDamageSource,
            };
            Some(vec![
                (
                    static_effect_ast(EffectSpec::Conditional {
                        condition: EffectCondition::AttachedObjectHasPermanentType(
                            PermanentType::Enchantment,
                        ),
                        effect: Box::new(EffectSpec::StaticSelectedPermanentEffects {
                            selector: attached_selector(PermanentType::Creature),
                            effects: vec![StaticPermanentEffect::GrantKeyword(
                                keywords::granted_flag(keyword)?,
                            )],
                        }),
                        otherwise: None,
                    }),
                    "static.attached_enchantment_keyword",
                    "continuous.attached_enchantment_keyword",
                ),
                (
                    static_effect_ast(EffectSpec::StaticDamageInterception {
                        source: StaticDamageSource::AttachedObject,
                        recipient: StaticDamageRecipient::All,
                        condition: StaticDamageCondition::AttachedObjectNotEnchantment,
                        outcome: StaticDamageOutcome::Prevent,
                    }),
                    "static.attached_enchantment_damage_prevention",
                    "continuous.attached_enchantment_damage_prevention",
                ),
            ])
        }
        _ => None,
    }
}

fn host_type_condition(
    kind: PermanentType,
    changes: &[ir::Change],
    source: Source<'_>,
) -> Option<Lowered> {
    let mut selector = attached_selector(PermanentType::Creature);
    selector.permanent_types.clear();
    let condition = EffectCondition::AttachedObjectHasPermanentType(kind);
    match changes {
        [
            ir::Change::Pump {
                power: ir::Expr::Constant(power),
                toughness: ir::Expr::Constant(toughness),
            },
        ] => Some((
            static_effect_ast(EffectSpec::Conditional {
                condition,
                effect: Box::new(EffectSpec::StaticPowerToughness {
                    power: *power,
                    toughness: *toughness,
                    selector,
                    keyword: None,
                }),
                otherwise: None,
            }),
            "static.attached_creature_characteristics",
            "continuous.attached_characteristics",
        )),
        [ir::Change::GrantAbility(granted)] => {
            let ir::Ability::Activated {
                origin: ir::ActivationOrigin::Ordinary,
                cost,
                limits,
                announcement,
                body,
            } = granted.as_ref()
            else {
                return None;
            };
            if !super::super::unannounced(announcement) {
                return None;
            }
            let quoted = attached_grants::quoted_ability(source.clause?)?;
            let (granted, granted_syntax, granted_mechanic) =
                super::super::mana::activated(cost, limits, body, Some(quoted))?;
            Some((
                crate::AbilityAst::StaticGrantAbility {
                    condition: Some(condition),
                    selector,
                    granted: Box::new(granted),
                    granted_syntax,
                    granted_mechanic,
                    granted_ability_ordinal: 0,
                },
                "static.attached_creature_grant_ability",
                "continuous.grant_ability",
            ))
        }
        _ => None,
    }
}

fn attached(object: &ir::ObjectRef) -> bool {
    matches!(object, ir::ObjectRef::AttachedTo(source) if matches!(source.as_ref(), ir::ObjectRef::Source))
}

fn attached_mana_value(value: &ir::Expr) -> bool {
    matches!(value, ir::Expr::ObjectProperty {
        object,
        property: ir::Property::ManaValue,
        information: ir::Information::CurrentOrLastKnown,
    } if attached(object))
}

fn prevents_attached_damage(ability: &ir::Ability) -> bool {
    use ir::{DamageEvent, DamageGrouping, DamageKind, DamageRecipients, DamageSubject};
    matches!(ability, ir::Ability::Replacement {
        active: ir::ReplacementActive::Battlefield,
        event: ir::ReplacementEvent::Damage(DamageEvent {
            source_kind: ir::ObjectKind::Permanent,
            sources: ir::ObjectFilter::SameObject(source),
            recipients: DamageRecipients::Any,
            kind: DamageKind::Any,
            grouping: DamageGrouping::SourceRecipient,
            subject: DamageSubject::Recipient,
        }),
        body,
    } if attached(source) && matches!(single_operation(body), Some(ir::Operation::ModifyEvent {
        change: ir::EventChange::PreventDamage(ir::DamagePrevention::All),
    })))
}
