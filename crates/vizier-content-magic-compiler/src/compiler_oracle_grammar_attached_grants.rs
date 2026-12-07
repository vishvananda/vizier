//! Lower a granted ability in the attached object's scope before linking it.

use crate::compiler::oracle_grammar::lowering::added_creature_type_name;

use oracle_ir_grammar::model::{
    ir,
    mtg_types::{CardType, SuperType},
};

use crate::{
    AbilityAst, EffectSpec, GrantedKeyword, PermanentType, StaticObjectRelation,
    StaticPermanentEffect,
};

use super::{Lowered, Source, aura, lower_ability, mechanics};
use crate::compiler::oracle_grammar::keywords;

#[path = "compiler_oracle_grammar_grant_operations.rs"]
mod operations;
pub(super) use operations::{lifecycle_tokens, power_exchange};

pub(in crate::compiler) fn lower(
    mut ability: &ir::Ability,
    equipment: bool,
    aura_host: Option<aura::Host>,
    source: Source<'_>,
    next_clause: Option<&str>,
) -> Option<(Vec<Lowered>, bool)> {
    while let ir::Ability::WithPresentation { ability: inner, .. } = ability {
        ability = inner;
    }
    let ir::Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected:
            ir::EffectSubjects::Objects(ir::ObjectSet::One(ir::ObjectRef::AttachedTo(attacher))),
        changes,
    } = ability
    else {
        return None;
    };
    if !matches!(attacher.as_ref(), ir::ObjectRef::Source) {
        return None;
    }
    let host = aura_host.or(equipment.then_some(aura::Host::Creature))?;
    if let [ir::Change::GrantKeyword(ir::Keyword::Ward(cost))] = changes.as_slice()
        && !equipment
        && !matches!(host, aura::Host::Player)
    {
        let mut selector = crate::compiler_static::attached_selector(PermanentType::Creature);
        if !host.creature()
            || source
                .clause
                .is_some_and(|clause| clause.starts_with("Enchanted permanent "))
        {
            selector.permanent_types.clear();
        }
        let grant = crate::compiler_ward::ward(mechanics::ward_cost(cost)?);
        return Some((
            vec![crate::compiler_static_attached_aura::attached_ward(
                selector, grant,
            )],
            true,
        ));
    }
    if host.creature() && !equipment {
        if let Some(parts) = named_characteristics_and_grant(changes, source) {
            return Some((parts, true));
        }
        let selector = crate::compiler_static::attached_selector(PermanentType::Creature);
        if let [
            ir::Change::GrantAbility(first),
            ir::Change::GrantAbility(second),
        ] = changes.as_slice()
        {
            let mut quoted = source.clause?.split('"');
            let (first_text, second_text, same_clause) =
                match std::array::from_fn(|_| quoted.next()) {
                    [Some(_), Some(first), Some(_), Some(second), Some(_), None] => {
                        (first, second, true)
                    }
                    [Some(_), Some(first), Some(_), None, None, None] => {
                        (first, quoted_ability(next_clause?)?, false)
                    }
                    _ => return None,
                };
            let grants = [(first, first_text), (second, second_text)]
                .into_iter()
                .map(|(ability, text)| {
                    let grant = nested(ability, Some(PermanentType::Creature), source, text)?;
                    crate::compiler_granted_ability::attached::grant_lowered(
                        selector.clone(),
                        grant,
                    )
                })
                .collect::<Option<Vec<_>>>()?;
            return Some((grants, same_clause));
        }
        if let [
            ir::Change::Pump {
                power: ir::Expr::Constant(power),
                toughness: ir::Expr::Constant(toughness),
            },
            keywords @ ..,
            ir::Change::GrantAbility(granted),
            ir::Change::Subtypes(ir::SubtypeEdit::Add(subtypes)),
        ] = changes.as_slice()
        {
            let [subtype] = subtypes.as_slice() else {
                return None;
            };
            let keywords = keywords
                .iter()
                .map(|change| match change {
                    ir::Change::GrantKeyword(keyword) => keywords::granted_flag(keyword),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?;
            if keywords.is_empty() || !matches!(granted.as_ref(), ir::Ability::Activated { .. }) {
                return None;
            }
            let granted = nested(
                granted,
                Some(PermanentType::Creature),
                source,
                quoted_ability(source.clause?)?,
            )?;
            let composite = crate::compiler_static::attached_granted_characteristics::grant(
                selector,
                *power,
                *toughness,
                keywords,
                added_creature_type_name(subtype)?,
                granted,
            )?;
            return Some((vec![composite], true));
        }
    }
    let [before @ .., ir::Change::GrantAbility(granted)] = changes.as_slice() else {
        return None;
    };
    if before.is_empty()
        && !equipment
        && matches!(host, aura::Host::Land)
        && let Some(lowered) = operations::named_token(granted)
    {
        return Some((vec![lowered], true));
    }
    if before.is_empty()
        && !equipment
        && let Some(granted) = intrinsic(host, granted)
    {
        return Some((vec![granted], true));
    }
    let holder_type = match host {
        host if host.creature() => Some(PermanentType::Creature),
        aura::Host::Land | aura::Host::ControlledLand | aura::Host::ControlledBasicLand => {
            Some(PermanentType::Land)
        }
        aura::Host::Permanent | aura::Host::ArtifactOrCreature | aura::Host::ArtifactOrLand => None,
        _ => return None,
    };
    let mut selector = crate::compiler_static::attached_selector(PermanentType::Creature);
    selector.permanent_types = holder_type.into_iter().collect();

    let clause = source.clause?;
    let same_clause = before.is_empty() || clause.contains('"');
    let quoted = if same_clause {
        quoted_ability(clause)?
    } else {
        quoted_ability(next_clause?)?
    };
    let grant = nested(granted, holder_type, source, quoted)?;
    if !matches!(
        grant.0,
        AbilityAst::ActivatedEffects { .. } | AbilityAst::TriggeredEffects { .. }
    ) {
        return None;
    }
    let modifier = match before {
        [] => None,
        [ir::Change::GrantKeyword(ir::Keyword::Ward(cost))] if host.creature() && same_clause => {
            Some(crate::compiler_granted_ability::attached::grant_lowered(
                selector.clone(),
                crate::compiler_ward::ward(mechanics::ward_cost(cost)?),
            )?)
        }
        [ir::Change::GrantKeyword(keyword)] if host.creature() && same_clause => Some((
            crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
                selector: selector.clone(),
                effects: vec![StaticPermanentEffect::GrantKeyword(keywords::granted_flag(
                    keyword,
                )?)],
            }),
            "static.attached_creature_keywords",
            "continuous.attached_keywords",
        )),
        _ => Some(host.continuous(before)?),
    };
    let mut granted = crate::compiler_granted_ability::attached::grant_lowered(selector, grant)?;
    if equipment {
        granted.2 = "continuous.attached_characteristics";
    }
    let parts = modifier.into_iter().chain([granted]).collect();
    Some((parts, same_clause))
}

fn named_characteristics_and_grant(
    changes: &[ir::Change],
    source: Source<'_>,
) -> Option<Vec<Lowered>> {
    use ir::{Change, Expr::Constant};
    let [
        Change::RemoveAllAbilities,
        Change::Subtypes(ir::SubtypeEdit::Replace(ir::SubtypeReplacement::Creature(subtypes))),
        Change::SetBasePowerToughness {
            power: Some(Constant(power)),
            toughness: Some(Constant(toughness)),
        },
        Change::GrantAbility(granted),
        Change::SetName(name),
    ] = changes
    else {
        return None;
    };
    let [subtype] = subtypes.as_slice() else {
        return None;
    };
    if name.is_empty() || !matches!(granted.as_ref(), ir::Ability::Activated { .. }) {
        return None;
    }
    let subtype = super::creature_type_name(subtype)?;
    vizier_content_magic::characteristic_subtype_tag(subtype)?;
    let selector = crate::compiler_static::attached_creature_selector(Vec::new());
    let granted = nested(
        granted,
        Some(PermanentType::Creature),
        source,
        quoted_ability(source.clause?)?,
    )?;
    let grant =
        crate::compiler_granted_ability::attached::grant_lowered(selector.clone(), granted)?;
    Some(
        crate::compiler_aura_characteristics::named_activated::compound(
            selector, *power, *toughness, subtype, name, grant,
        ),
    )
}

fn nested(
    granted: &ir::Ability,
    holder_type: Option<PermanentType>,
    source: Source<'_>,
    quoted: &str,
) -> Option<Lowered> {
    let granted_source = Source {
        text: quoted,
        name: source.name,
        clause: Some(quoted),
        entry_choices: &[],
        label: None,
        has_unique_entry_number: false,
    };
    operations::lower(granted, holder_type, granted_source)
        .or_else(|| super::tokens::granted_step(granted, granted_source.clause))
        .or_else(|| lower_ability(granted, false, None, holder_type, false, granted_source))
}

fn intrinsic(host: aura::Host, granted: &ir::Ability) -> Option<Lowered> {
    use crate::compiler_static::{
        attached_characteristics::fixed_characteristics, attached_selector,
    };
    let mut selector = attached_selector(PermanentType::Creature);
    if is_unparameterized(granted, ir::Mechanic::Phasing)
        && matches!(
            host,
            aura::Host::Permanent | aura::Host::ArtifactOrCreature | aura::Host::ArtifactOrLand
        )
    {
        selector.permanent_types = PermanentType::ALL.to_vec();
        return Some(fixed_characteristics(
            selector,
            None,
            vec![GrantedKeyword::Phasing],
            None,
        ));
    }
    if !host.creature() {
        return None;
    }
    if is_unparameterized(granted, ir::Mechanic::Banding) {
        return Some(fixed_characteristics(
            selector,
            None,
            vec![GrantedKeyword::Banding],
            None,
        ));
    }
    let ir::Ability::Mechanic {
        mechanic,
        cost: None,
        amount: Some(ir::Expr::Constant(amount)),
        filter: None,
    } = granted
    else {
        return None;
    };
    let amount = u32::try_from(*amount).ok().filter(|amount| *amount > 0)?;
    match mechanic {
        ir::Mechanic::Poisonous => {
            Some(crate::compiler_static::attached_aura_abilities::grant_poisonous(selector, amount))
        }
        ir::Mechanic::Toxic => crate::compiler_granted_ability::attached::grant_lowered(
            selector,
            crate::compiler_toxic::toxic(amount),
        ),
        _ => None,
    }
}

pub(super) fn is_unparameterized(ability: &ir::Ability, expected: ir::Mechanic) -> bool {
    matches!(ability, ir::Ability::Mechanic {
        mechanic, cost: None, amount: None, filter: None,
    } if *mechanic == expected)
}

pub(super) fn battlefield(
    objects: &ir::ObjectSet,
    ability: &ir::Ability,
    clause: Option<&str>,
) -> Option<Lowered> {
    let selector = super::permanents::battlefield_selector(objects)?;
    if let [subtype] = selector.subtypes.as_slice()
        && selector.object_relation == StaticObjectRelation::OtherThanSource
    {
        let expected = crate::compiler_aura::tribal_selector(subtype, false);
        let mut expected_input = expected.clone();
        expected_input.permanent_types.clear();
        if selector == expected_input && matches!(ability, ir::Ability::Activated { .. }) {
            let quoted = quoted_ability(clause?)?;
            let mut lowered = crate::compiler_granted_ability::object_set_grant(
                expected,
                lower_ability(
                    ability,
                    false,
                    None,
                    None,
                    false,
                    Source {
                        name: "",
                        text: quoted,
                        clause: Some(quoted),
                        entry_choices: &[],
                        label: None,
                        has_unique_entry_number: false,
                    },
                )?,
            );
            lowered.1 = "static.other_subtype_grant_ability";
            return Some(lowered);
        }
    }
    let ir::Ability::Mechanic {
        mechanic,
        cost,
        amount,
        filter: None,
    } = ability
    else {
        return None;
    };
    match (mechanic, cost, amount) {
        (ir::Mechanic::Riot, None, None) => {
            let mut expected = crate::compiler_static_power_toughness::creature_selector(None);
            expected.controller = crate::StaticControllerScope::SourceController;
            expected.object_relation = StaticObjectRelation::Nontoken;
            (selector == expected).then(|| {
                crate::compiler_granted_ability::object_set_grant(
                    selector,
                    crate::compiler_riot::riot(),
                )
            })
        }
        (ir::Mechanic::Fabricate, None, Some(ir::Expr::Constant(amount))) => {
            let mut expected = crate::compiler_static_power_toughness::creature_selector(None);
            expected.controller = crate::StaticControllerScope::SourceController;
            expected.object_relation = StaticObjectRelation::OtherNontokenThanSource;
            (selector == expected)
                .then(|| crate::compiler_fabricate::fabricate(*amount))
                .flatten()
                .map(|fabricate| {
                    crate::compiler_granted_ability::object_set_grant(selector, fabricate)
                })
        }
        (ir::Mechanic::Frenzy, None, Some(ir::Expr::Constant(amount))) => {
            let [subtype] = selector.subtypes.as_slice() else {
                return None;
            };
            let mut expected = crate::compiler_aura::tribal_selector(subtype, true);
            expected.object_relation = StaticObjectRelation::Any;
            let amount = u32::try_from(*amount).ok().filter(|amount| *amount > 0)?;
            (selector == expected)
                .then(|| crate::compiler_static::subtype::grant_frenzy(selector, amount))
        }
        (ir::Mechanic::CumulativeUpkeep, Some(cost), None) => {
            let expected =
                crate::compiler_static_power_toughness::creature_selector(Some(selector.color?));
            if selector != expected {
                return None;
            }
            Some(crate::compiler_granted_ability::object_set_grant(
                selector,
                mechanics::cumulative_upkeep(cost)?,
            ))
        }
        _ => None,
    }
}

/// Grant the affected graveyard card a scavenge ability priced by its own mana cost.
pub(super) fn graveyard_scavenge(
    objects: &ir::ObjectSet,
    changes: &[ir::Change],
    reminder: bool,
) -> Option<Lowered> {
    use ir::{ObjectFilter, PlayerRef, PlayerSet};
    if !matches!(
        objects,
        ir::ObjectSet::Zone {
            kind: ir::ObjectKind::Card,
            scope: ir::ZoneScope::Players {
                players: PlayerSet::One(PlayerRef::AbilityController),
                zone: ir::EventZone::Graveyard,
            },
            filter: ObjectFilter::CardType(CardType::Creature),
        }
    ) {
        return None;
    }
    let [ir::Change::GrantAbility(ability)] = changes else {
        return None;
    };
    let ir::Ability::Mechanic {
        mechanic: ir::Mechanic::Scavenge,
        cost: Some(cost),
        amount: None,
        filter: None,
    } = ability.as_ref()
    else {
        return None;
    };
    if !matches!(
        cost.parts.as_slice(),
        [ir::CostPart::ManaCostOf(ir::ObjectRef::Source)]
    ) {
        return None;
    }
    let mut selector = crate::compiler_static_power_toughness::creature_selector(None);
    selector.controller = crate::StaticControllerScope::Any;
    selector.object_relation = StaticObjectRelation::CardsInSourceControllerGraveyard;
    let mut granted = crate::compiler_activated::scavenge::source_cost_scavenge();
    if reminder {
        granted.2 = "keyword.scavenge.reminder";
    }
    Some(crate::compiler_granted_ability::object_set_grant(
        selector, granted,
    ))
}

/// Cast Through Time's exact controlled spell domain (not a cast-history filter).
pub(super) fn spell_rebound(objects: &ir::ObjectSet, changes: &[ir::Change]) -> Option<Lowered> {
    use ir::{ObjectFilter as Filter, PlayerRef, PlayerSet};
    let [ir::Change::GrantAbility(ability)] = changes else {
        return None;
    };
    if !is_unparameterized(ability, ir::Mechanic::Rebound) {
        return None;
    }
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Spell,
        scope: ir::ZoneScope::Shared(ir::EventZone::Stack),
        filter: Filter::AllOf(filters),
    } = objects
    else {
        return None;
    };
    let [first, second] = filters.as_slice() else {
        return None;
    };
    let controlled = |f: &Filter| {
        matches!(
            f,
            Filter::ControlledBy(PlayerSet::One(PlayerRef::AbilityController))
        )
    };
    let domain = |f: &Filter| {
        matches!(f, Filter::AnyOf(types) if matches!(types.as_slice(),
        [Filter::CardType(CardType::Instant), Filter::CardType(CardType::Sorcery)] |
        [Filter::CardType(CardType::Sorcery), Filter::CardType(CardType::Instant)]))
    };
    ((controlled(first) && domain(second)) || (domain(first) && controlled(second)))
        .then(crate::compiler_conspire_grant::rebound_grant)
}

pub(super) fn spell_conspire(objects: &ir::ObjectSet, changes: &[ir::Change]) -> Option<Lowered> {
    use ir::{ObjectFilter as Filter, PlayerRef, PlayerSet};
    use vizier_content_magic::SpellGrantFilter;
    let [ir::Change::GrantAbility(ability)] = changes else {
        return None;
    };
    if !is_unparameterized(ability, ir::Mechanic::Conspire) {
        return None;
    }
    let ir::ObjectSet::Zone {
        kind: ir::ObjectKind::Spell,
        scope: ir::ZoneScope::Shared(ir::EventZone::Stack),
        filter,
    } = objects
    else {
        return None;
    };
    let cast_by_controller = |filter: &Filter| {
        matches!(
            filter,
            Filter::Cast {
                by: Some(PlayerSet::One(PlayerRef::AbilityController)),
                from: None,
            }
        )
    };
    let filter = match filter {
        filter if cast_by_controller(filter) => SpellGrantFilter::All,
        Filter::AllOf(filters) => {
            let (cast, qualifier) = match filters.as_slice() {
                [cast, qualifier] if cast_by_controller(cast) => (cast, qualifier),
                [qualifier, cast] => (cast, qualifier),
                _ => return None,
            };
            if !cast_by_controller(cast) {
                return None;
            }
            match qualifier {
                Filter::Not(inner)
                    if matches!(inner.as_ref(), Filter::CardType(CardType::Creature)) =>
                {
                    SpellGrantFilter::Noncreature
                }
                Filter::AnyOf(types)
                    if matches!(
                        types.as_slice(),
                        [
                            Filter::CardType(CardType::Instant),
                            Filter::CardType(CardType::Sorcery)
                        ] | [
                            Filter::CardType(CardType::Sorcery),
                            Filter::CardType(CardType::Instant)
                        ]
                    ) =>
                {
                    SpellGrantFilter::InstantOrSorcery
                }
                _ => return None,
            }
        }
        _ => return None,
    };
    Some(crate::compiler_conspire_grant::conspire_grant(filter))
}

pub(super) fn legendary_bands(objects: &ir::ObjectSet, changes: &[ir::Change]) -> Option<Lowered> {
    use ir::ObjectFilter::{AllOf, CardType as Type, Supertype};
    let [ir::Change::GrantAbility(granted)] = changes else {
        return None;
    };
    let ir::Ability::Mechanic {
        mechanic: ir::Mechanic::BandsWithOthers,
        cost: None,
        amount: None,
        filter: Some(AllOf(filters)),
    } = granted.as_ref()
    else {
        return None;
    };
    if !matches!(
        filters.as_slice(),
        [Type(CardType::Creature), Supertype(SuperType::Legendary)]
            | [Supertype(SuperType::Legendary), Type(CardType::Creature)]
    ) {
        return None;
    }
    let selector = super::permanents::battlefield_selector(objects)?;
    (selector == crate::compiler_banding::legendary_bands_selector(selector.color?))
        .then(|| crate::compiler_banding::grant_legendary_bands(selector))
}

pub(super) fn quoted_ability(text: &str) -> Option<&str> {
    let mut parts = text.split('"');
    parts.next()?;
    let body = parts.next()?;
    parts.next()?;
    parts.next().is_none().then_some(body)
}

#[cfg(test)]
mod graveyard_scavenge_tests {
    use super::*;

    fn lowers(value: serde_json::Value) -> bool {
        let ability: ir::Ability = serde_json::from_value(value).expect("pinned grammar AST");
        let ir::Ability::WithPresentation { ability, .. } = ability else {
            panic!("presentation")
        };
        let ir::Ability::Static {
            affected: ir::EffectSubjects::Objects(objects),
            changes,
            ..
        } = *ability
        else {
            panic!("static")
        };
        graveyard_scavenge(&objects, &changes, false).is_some()
    }

    #[test]
    fn source_cost_grant_requires_the_exact_zone_controller_type_and_cost() {
        let original: serde_json::Value =
            serde_json::from_str(include_str!("testdata/varolz-ability-ast.json")).unwrap();
        assert!(lowers(original.clone()));
        let mut wrong_zone = original.clone();
        wrong_zone["args"]["ability"]["args"]["affected"]["Objects"]["args"]["scope"]["Players"]
            ["zone"] = "Hand".into();
        assert!(!lowers(wrong_zone));
        let mut wrong_type = original.clone();
        wrong_type["args"]["ability"]["args"]["affected"]["Objects"]["args"]["filter"]["args"] =
            "Artifact".into();
        assert!(!lowers(wrong_type));
        let mut wrong_cost = original;
        wrong_cost["args"]["ability"]["args"]["changes"][0]["args"]["args"]["cost"]["parts"] =
            serde_json::json!([]);
        assert!(!lowers(wrong_cost));
    }
}
