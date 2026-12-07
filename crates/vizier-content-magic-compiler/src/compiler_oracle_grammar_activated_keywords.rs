//! Temporary keyword changes bound to source, host or announced target.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::ability_spec::{activated_effects, one};
use crate::{ActivationSpec, EffectDuration, EffectRecipient, EffectSpec, GrantedKeyword};

use super::{
    Lowered, aura, creature_permanent, first_target, single_target, spell_program, target_domain,
    unannounced,
};

pub(super) fn grant(
    activation: ActivationSpec,
    announcement: &ir::Announcement,
    objects: &ir::ObjectSet,
    keyword: GrantedKeyword,
    host: Option<aura::Host>,
) -> Option<Lowered> {
    if first_target(objects) {
        return target_grant(
            activation,
            announcement,
            keyword,
            EffectDuration::UntilEndOfTurn,
        );
    }
    if !unannounced(announcement) {
        return None;
    }
    let (recipient, syntax) = match objects {
        ir::ObjectSet::One(ir::ObjectRef::Source) => {
            (EffectRecipient::Source, "activated.self_grant_keyword_eot")
        }
        ir::ObjectSet::One(ir::ObjectRef::AttachedToCurrentOrLastKnown(source))
            if matches!(source.as_ref(), ir::ObjectRef::Source)
                && host.is_some_and(aura::Host::creature) =>
        {
            let syntax = if keyword == GrantedKeyword::Vigilance {
                "activated.attached_vigilance_until_end_of_turn"
            } else {
                "activated.attached_keyword_eot"
            };
            (EffectRecipient::AttachedObject, syntax)
        }
        _ => return None,
    };
    Some((
        activated_effects(
            activation,
            Vec::new(),
            vec![EffectSpec::GrantKeyword { keyword, recipient }],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        syntax,
        "continuous.grant_keyword_until_end_of_turn",
    ))
}

pub(super) fn target_grant(
    activation: ActivationSpec,
    announcement: &ir::Announcement,
    keyword: GrantedKeyword,
    duration: EffectDuration,
) -> Option<Lowered> {
    let target = single_target(announcement)?;
    let predicate = spell_program::creature_filter(target)
        .or_else(|| power_limited_creature(target))
        .or_else(|| {
            if duration == EffectDuration::UntilEndOfTurn {
                super::activation_targets::temporary_creature(target)
            } else {
                None
            }
        })
        .or_else(|| counter_qualified_creature(target))?;
    Some(crate::compiler_activated::target_keyword_grant(
        activation, predicate, keyword, duration,
    ))
}

fn counter_qualified_creature(target: &ir::TargetSpec) -> Option<crate::TargetSpecPredicate> {
    use ir::ObjectFilter::{AllOf, CardType as Type, Counters};
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) {
        return None;
    }
    let AllOf(filters) = &target.filter else {
        return None;
    };
    let ([Type(CardType::Creature), filter] | [filter, Type(CardType::Creature)]) =
        filters.as_slice()
    else {
        return None;
    };
    let Counters {
        kind: Some(kind),
        comparison: ir::Comparison::Greater,
        value: ir::Expr::Constant(0),
    } = filter
    else {
        return None;
    };
    Some(crate::TargetSpecPredicate::ObjectNumericComparison(
        crate::TargetSpecNumericComparison {
            role: crate::TargetSpecObjectRole::Permanent,
            required_types: vec![crate::PermanentType::Creature],
            value: crate::TargetSpecNumericValue::Counter(super::permanents::counter(kind)?),
            comparison: crate::TargetSpecComparison::GreaterThanOrEqual,
            operand: crate::NumberExpr::Constant(1),
        },
    ))
}

fn power_limited_creature(target: &ir::TargetSpec) -> Option<crate::TargetSpecPredicate> {
    use ir::ObjectFilter::{AllOf, CardType as Type, Property};
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) {
        return None;
    }
    let AllOf(filters) = &target.filter else {
        return None;
    };
    let ([Type(CardType::Creature), filter] | [filter, Type(CardType::Creature)]) =
        filters.as_slice()
    else {
        return None;
    };
    let Property {
        property: ir::Property::Power,
        test:
            ir::NumberTest::Compare {
                comparison: ir::Comparison::LessOrEqual,
                value: ir::Expr::Constant(maximum),
            },
    } = filter
    else {
        return None;
    };
    Some(crate::TargetSpecPredicate::CreaturePowerAtMost(*maximum))
}

pub(super) fn remove(
    activation: ActivationSpec,
    announcement: &ir::Announcement,
    objects: &ir::ObjectSet,
    changes: &[ir::Change],
) -> Option<Lowered> {
    use ir::Change::LosesAbility;
    if !first_target(objects) {
        return None;
    }
    let target = single_target(announcement)?;
    if creature_permanent(target) {
        match changes {
            [LosesAbility(all)] if keyword_term(all) == Some("AnyBandsWithOthers") => {
                return Some(crate::compiler_banding::remove_banding_abilities(
                    activation, false,
                ));
            }
            [LosesAbility(banding), LosesAbility(all)]
                if keyword_term(banding) == Some("Banding")
                    && keyword_term(all) == Some("AnyBandsWithOthers") =>
            {
                return Some(crate::compiler_banding::remove_banding_abilities(
                    activation, true,
                ));
            }
            _ => {}
        }
    }
    let [LosesAbility(operand)] = changes else {
        return None;
    };
    let keyword = super::super::keywords::removed_flag(operand).or_else(|| landwalk(operand))?;
    Some((
        activated_effects(
            activation,
            vec![one(spell_program::creature_filter(target)?)],
            vec![EffectSpec::RemoveKeyword {
                keyword,
                recipient: EffectRecipient::Target,
            }],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "activated.target_remove_keyword_eot",
        "continuous.remove_keyword_until_end_of_turn",
    ))
}

pub(in crate::compiler::oracle_grammar) fn keyword_term(operand: &ir::Operand) -> Option<&str> {
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = operand
    else {
        return None;
    };
    (family == "CheckHasable" && operands.is_empty()).then_some(form)
}

fn landwalk(operand: &ir::Operand) -> Option<GrantedKeyword> {
    let ir::Operand::Term {
        family,
        form,
        operands,
    } = operand
    else {
        return None;
    };
    let [ir::Operand::Objects(objects)] = operands.as_slice() else {
        return None;
    };
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Permanent,
        scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
        filter: filter @ ir::ObjectFilter::Subtype(_),
    } = objects
    else {
        return None;
    };
    if family != "CheckHasable" || form != "Landwalk" {
        return None;
    }
    super::super::keywords::granted_flag(&ir::Keyword::Landwalk(Box::new(filter.clone())))
}
