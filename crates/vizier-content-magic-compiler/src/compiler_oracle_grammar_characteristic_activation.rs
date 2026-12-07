//! Characteristic changes preserve the subject and duration of each snapshot.
use oracle_ir::vocabulary::CreatureType;
use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SuperType},
};

use crate::{
    CardTypeChangeMode, EffectDuration, PermanentType, StaticPermanentEffect as Part, TargetSpec,
    compiler_activated_characteristic_bundle as bundle,
};

use super::{
    Lowered, activation, first_target, single_operation, single_target, target_domain, unannounced,
};
use ir::{
    Change, ChangeMode, EffectEvaluation, EffectSubjects, Expr::Constant, ObjectFilter as Filter,
    ObjectRef, ObjectSet, Operation, PlayerRef::AbilityController, PlayerSet::One,
};

struct ChangeBundle {
    targets: Vec<TargetSpec>,
    condition: Option<String>,
    parts: Vec<Part>,
    grant: Option<Lowered>,
    duration: EffectDuration,
}

pub(super) fn lower(
    cost: &ir::Cost,
    limits: &ir::ActivationLimits,
    announcement: &ir::Announcement,
    body: &ir::Program,
) -> Option<Lowered> {
    let changes = if unannounced(announcement) {
        self_change(body)?
    } else {
        animate_controlled_land(single_target(announcement)?, single_operation(body)?)?
    };
    let (base, additional) = activation::fixed_cost(cost, limits)?;
    Some(bundle::activated(
        base,
        additional.into_iter().collect(),
        changes.targets,
        changes.condition,
        changes.parts,
        changes.grant,
        changes.duration,
    ))
}

fn self_change(body: &ir::Program) -> Option<ChangeBundle> {
    let (condition, program) = match body.instructions.as_slice() {
        [
            ir::Instruction::If {
                condition:
                    ir::Condition::ObjectMatches {
                        object: ObjectRef::Source,
                        filter: Filter::Subtype(subtype),
                    },
                then,
                otherwise,
            },
        ] if otherwise.instructions.is_empty() => (
            Some(super::tokens::creature_subtype(subtype)?.to_owned()),
            then,
        ),
        _ => (None, body),
    };
    let Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: EffectSubjects::Objects(ObjectSet::One(ObjectRef::Source)),
        changes,
        duration: ir::Duration::Indefinite,
        evaluation: EffectEvaluation::Snapshot,
    } = single_operation(program)?
    else {
        return None;
    };
    let (parts, grant) = match (condition.as_ref(), changes.as_slice()) {
        (
            None,
            [
                Change::Subtypes(ir::SubtypeEdit::Replace(ir::SubtypeReplacement::Creature(
                    subtypes,
                ))),
                Change::SetBasePowerToughness {
                    power: Some(Constant(power)),
                    toughness: Some(Constant(toughness)),
                },
                Change::GrantKeyword(keyword),
            ],
        ) => {
            let mut parts = replacement_subtype_parts(subtypes)?;
            parts.extend([
                Part::SetBasePowerToughness {
                    power: *power,
                    toughness: *toughness,
                },
                Part::GrantKeyword(super::super::keywords::granted_flag(keyword)?),
            ]);
            (parts, None)
        }
        (
            Some(_),
            [
                Change::AddSupertype(SuperType::Legendary),
                Change::AddCardType(CardType::Creature),
                Change::SetName(name),
                Change::SetBasePowerToughness {
                    power: Some(Constant(power)),
                    toughness: Some(Constant(toughness)),
                },
                Change::GrantAbility(granted),
            ],
        ) if !name.is_empty() => {
            let ir::Ability::Static {
                kind: ir::StaticKind::Ordinary,
                affected: EffectSubjects::Objects(objects),
                changes,
            } = granted.as_ref()
            else {
                return None;
            };
            let [Change::GrantKeyword(keyword)] = changes.as_slice() else {
                return None;
            };
            let grant = crate::compiler_selected_keyword::selected_keyword(
                super::permanents::battlefield_selector(objects)?,
                super::super::keywords::granted_flag(keyword)?,
            );
            (
                vec![
                    Part::GrantSupertype(crate::Supertype::Legendary),
                    Part::ChangeCardTypes {
                        card_types: vec![PermanentType::Creature],
                        subtype: None,
                        type_change: CardTypeChangeMode::RetainExisting,
                    },
                    Part::SetCardName(name.clone()),
                    Part::SetBasePowerToughness {
                        power: *power,
                        toughness: *toughness,
                    },
                ],
                Some(grant),
            )
        }
        _ => return None,
    };
    Some(ChangeBundle {
        targets: Vec::new(),
        condition,
        parts,
        grant,
        duration: EffectDuration::Permanent,
    })
}

fn animate_controlled_land(target: &ir::TargetSpec, operation: &Operation) -> Option<ChangeBundle> {
    if !target_domain(
        target,
        &ir::ObjectKind::Permanent,
        ir::EventZone::Battlefield,
    ) {
        return None;
    }
    let Filter::AllOf(filters) = &target.filter else {
        return None;
    };
    if !matches!(
        filters.as_slice(),
        [
            Filter::CardType(CardType::Land),
            Filter::ControlledBy(One(AbilityController))
        ] | [
            Filter::ControlledBy(One(AbilityController)),
            Filter::CardType(CardType::Land)
        ]
    ) {
        return None;
    }
    let Operation::CreateContinuousEffect {
        source: ObjectRef::Source,
        affected: EffectSubjects::Objects(objects),
        changes,
        duration:
            ir::Duration::WhileMatches {
                object: ObjectRef::Source,
                filter,
            },
        evaluation: EffectEvaluation::Snapshot,
    } = operation
    else {
        return None;
    };
    if !first_target(objects) || !matches!(filter, Filter::Tapped) {
        return None;
    }
    let [
        Change::SetBasePowerToughness {
            power: Some(Constant(power)),
            toughness: Some(Constant(toughness)),
        },
        Change::Colors {
            colors,
            mode: ChangeMode::Set,
        },
        Change::Subtypes(ir::SubtypeEdit::Add(subtypes)),
        Change::AddCardType(CardType::Creature),
        Change::GrantKeyword(keyword),
    ] = changes.as_slice()
    else {
        return None;
    };
    let [color] = colors.as_slice() else {
        return None;
    };
    let names = subtypes
        .iter()
        .map(super::added_creature_type_name)
        .collect::<Option<Vec<_>>>()?;
    let mut parts = bundle::subtype_parts(names.into_iter(), false)?;
    parts.extend([
        Part::SetColors(vec![super::color(color)?]),
        Part::SetBasePowerToughness {
            power: *power,
            toughness: *toughness,
        },
        Part::GrantKeyword(super::super::keywords::granted_flag(keyword)?),
    ]);
    Some(ChangeBundle {
        targets: vec![crate::ability_spec::one(target_from_selector(
            super::permanents::permanent_selector(&target.filter)?,
        )?)],
        condition: None,
        parts,
        grant: None,
        duration: EffectDuration::WhileSourceRemainsTapped,
    })
}

fn replacement_subtype_parts(subtypes: &[CreatureType]) -> Option<Vec<Part>> {
    let names = subtypes
        .iter()
        .map(super::creature_type_name)
        .collect::<Option<Vec<_>>>()?;
    bundle::subtype_parts(names.into_iter(), true)
}

fn target_from_selector(
    selector: crate::StaticPermanentSelector,
) -> Option<crate::TargetSpecPredicate> {
    if selector.supertype.is_some()
        || selector.tapped.is_some()
        || selector.attacking
        || selector.blocking
        || selector.object_relation != crate::StaticObjectRelation::Any
    {
        return None;
    }
    let controller = match selector.controller {
        crate::StaticControllerScope::Any => crate::TargetSpecControllerRelation::Any,
        crate::StaticControllerScope::OpponentOfSourceController => {
            crate::TargetSpecControllerRelation::OpponentOfSourceController
        }
        crate::StaticControllerScope::SourceController => {
            crate::TargetSpecControllerRelation::SourceController
        }
        crate::StaticControllerScope::EnchantedPlayer => return None,
    };
    if selector.excluded_permanent_types.is_empty()
        && selector.subtypes.is_empty()
        && selector.color.is_none()
        && selector.supertype.is_none()
    {
        match controller {
            crate::TargetSpecControllerRelation::Any => {
                return Some(if selector.permanent_types.is_empty() {
                    crate::TargetSpecPredicate::Permanent
                } else {
                    crate::TargetSpecPredicate::PermanentTypes(selector.permanent_types)
                });
            }
            crate::TargetSpecControllerRelation::OpponentOfSourceController => {
                return Some(crate::TargetSpecPredicate::OpponentPermanentTypes(
                    selector.permanent_types,
                ));
            }
            crate::TargetSpecControllerRelation::SourceController
                if selector.permanent_types.len() > 1 =>
            {
                return Some(crate::TargetSpecPredicate::SourceControllerPermanentTypes(
                    selector.permanent_types,
                ));
            }
            crate::TargetSpecControllerRelation::SourceController
            | crate::TargetSpecControllerRelation::NotSourceController
            | crate::TargetSpecControllerRelation::ControllerControlsBasicLand(_) => {}
        }
    }
    // Characteristics predicates require every listed type. A type alternative
    // with other qualifiers has no exact representation in that predicate.
    if selector.permanent_types.len() > 1 {
        return None;
    }
    // Refuse state qualifiers until this lowering represents them exactly.
    if selector.tapped.is_some() || selector.attacking || selector.blocking {
        return None;
    }
    Some(crate::TargetSpecPredicate::PermanentCharacteristics {
        required_types: selector.permanent_types,
        required_supertypes: Vec::new(),
        required_subtypes: selector.subtypes,
        required_keywords: Vec::new(),
        required_colors: if selector.color_negated {
            Vec::new()
        } else {
            selector.color.into_iter().collect()
        },
        excluded_types: selector.excluded_permanent_types,
        excluded_colors: if selector.color_negated {
            selector.color.into_iter().collect()
        } else {
            Vec::new()
        },
        excluded_supertypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        controller,
        owner: crate::TargetSpecOwnerRelation::Any,
        nontoken: false,
        attacking: None,
        exclude_source: false,
        comparisons: Vec::new(),
    })
}
