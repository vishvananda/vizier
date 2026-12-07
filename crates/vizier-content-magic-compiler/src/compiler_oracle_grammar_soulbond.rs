//! The live source-and-partner selector for printed paired modifiers.

use oracle_ir_grammar::model::ir;

use crate::{AbilityAst, PermanentType, compiler_soulbond_static};

use super::super::keywords;
use super::{Lowered, Source, attached_grants, lower_ability, without_presentation};

pub(super) fn paired(
    condition: &ir::Condition,
    then: &[ir::Ability],
    source: Source<'_>,
) -> Option<Lowered> {
    use ir::{Change, Expr, ObjectFilter, ObjectRef};

    if !matches!(
        condition,
        ir::Condition::ObjectMatches {
            object: ObjectRef::Source,
            filter: ObjectFilter::State(ir::ObjectState::Paired),
        }
    ) {
        return None;
    }
    let [static_ability] = then else {
        return None;
    };
    let ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected:
            ir::EffectSubjects::Objects(ir::ObjectSet::Zone {
                kind: ir::ObjectKind::Permanent,
                scope: ir::ZoneScope::Shared(ir::EventZone::Battlefield),
                filter: ObjectFilter::AnyOf(members),
            }),
        changes,
    } = without_presentation(static_ability)
    else {
        return None;
    };
    let ([
        ObjectFilter::SameObject(ObjectRef::Source),
        ObjectFilter::SameObject(partner),
    ]
    | [
        ObjectFilter::SameObject(partner),
        ObjectFilter::SameObject(ObjectRef::Source),
    ]) = members.as_slice()
    else {
        return None;
    };
    if !matches!(partner, ObjectRef::PairedWith(holder) if matches!(holder.as_ref(), ObjectRef::Source))
    {
        return None;
    }

    match changes.as_slice() {
        [
            Change::Pump {
                power: Expr::Constant(power),
                toughness: Expr::Constant(toughness),
            },
        ] => Some(compiler_soulbond_static::pair_modifier(
            *power, *toughness, None,
        )),
        [Change::GrantKeyword(keyword)] => Some(compiler_soulbond_static::pair_modifier(
            0,
            0,
            Some(keywords::granted_flag(keyword)?),
        )),
        [Change::GrantAbility(granted)] => {
            let printed = attached_grants::quoted_ability(source.clause?)?;
            let nested_source = Source {
                text: printed,
                name: source.name,
                clause: Some(printed),
                entry_choices: &[],
                label: None,
                has_unique_entry_number: false,
            };
            let lowered = lower_ability(
                granted,
                false,
                None,
                Some(PermanentType::Creature),
                false,
                nested_source,
            )?;
            matches!(
                lowered.0,
                AbilityAst::ActivatedEffects { .. } | AbilityAst::TriggeredEffects { .. }
            )
            .then(|| compiler_soulbond_static::pair_ability(lowered))
        }
        _ => None,
    }
}
