//! What permanents add to and take from the cost of a spell that is cast face
//! down (rules 601.2f and 702.37c). The spell has only the characteristics of
//! a face-down spell (rule 708.2a), so a change applies when its description
//! accepts those. A change that the card's own text makes is not one of them.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{
    ColoredCostReduction, SpellCostPayer, StaticCostModifier, decode_static_cost_modifier,
};
use vizier_core::{ObjectId, PlayerId};

use super::MagicEngine;
use super::cost_spell_filter::{self, AsCast, Filter};
use crate::state::{
    GameInt, ManaRequirement, ObjectReference, RulesSource, derive_characteristics_shared,
};

/// The changes of one cost, apart from the increases.
#[derive(Default)]
pub(super) struct Reductions {
    pub(super) generic: u32,
    pub(super) colored: Vec<(RulesSource, ColoredCostReduction)>,
}

/// Adds the increases of the permanents to `requirements` and collects their
/// reductions, for the spell that `caster` casts face down. `None` is a
/// condition or a count that cannot be evaluated. One pass over the sources of
/// cost changes.
pub(super) fn apply(
    engine: &MagicEngine,
    caster: PlayerId,
    object: ObjectId,
    spell: &AsCast<'_>,
    requirements: &mut Vec<ManaRequirement>,
    reductions: &mut Reductions,
) -> Option<()> {
    for source in engine.static_cost_source_candidates() {
        let Ok(characteristics) = derive_characteristics_shared(
            &engine.state,
            engine.pack.catalog(),
            &engine.characteristic_rules,
            source,
        ) else {
            continue;
        };
        let Ok(instances) =
            engine
                .rules_query()
                .ability_instances(source, &characteristics.abilities, |ability| {
                    ability
                        .programs
                        .continuous
                        .iter()
                        .filter_map(|program| engine.pack.catalog().program(*program))
                        .any(|program| decode_static_cost_modifier(program).is_ok())
                })
        else {
            continue;
        };
        for (program, condition) in instances.into_iter().flat_map(|ability| {
            ability
                .programs
                .continuous
                .iter()
                .map(|program| (*program, ability.programs.condition))
        }) {
            let Some(modifier) = engine
                .pack
                .catalog()
                .program(program)
                .and_then(|program| decode_static_cost_modifier(program).ok())
            else {
                continue;
            };
            let modifier = super::text_words::static_cost_modifier(
                modifier,
                &characteristics.text_substitutions,
            );
            let change = matched(engine, caster, object, spell, source, modifier);
            let Some((generic, increase)) = change else {
                continue;
            };
            let (generic, colored) = if let StaticCostModifier::FilteredSpellAdjustment {
                count: Some(register),
                ..
            } = modifier
            {
                // Its condition program is the count.
                let counted = super::cost_count::adjustment(
                    engine, generic, increase, register, condition?, source, object,
                )?;
                (amount_of(counted), None)
            } else {
                if !engine
                    .rules_query()
                    .static_guard_holds(source, condition)
                    .ok()?
                {
                    continue;
                }
                let colored = super::cost_count::colored_units(
                    engine,
                    modifier,
                    condition,
                    Some(caster),
                    Some(object),
                )?;
                (generic, colored)
            };
            if increase {
                requirements.push(ManaRequirement::Generic(GameInt::new(i64::from(generic))));
            } else {
                reductions.generic = reductions.generic.checked_add(generic)?;
                reductions.colored.extend(
                    colored.map(|colored| {
                        (RulesSource::Object(ObjectReference::Live(source)), colored)
                    }),
                );
            }
        }
    }
    Some(())
}

const fn amount_of(modification: vizier_content_magic::StaticGenericCostModification) -> u32 {
    use vizier_content_magic::StaticGenericCostModification as Modification;
    match modification {
        Modification::Increase(amount) | Modification::Reduce { amount, .. } => amount,
        Modification::IncreaseColored { .. } | Modification::LoyaltyCounters(_) => 0,
    }
}

/// The generic amount that `modifier` of `source` states for this spell, and
/// whether it is an increase. `None` is a change of other spells or of no
/// spell.
fn matched(
    engine: &MagicEngine,
    caster: PlayerId,
    object: ObjectId,
    spell: &AsCast<'_>,
    source: ObjectId,
    modifier: StaticCostModifier<'_>,
) -> Option<(u32, bool)> {
    let controls = || engine.controller(source) == Some(caster);
    match modifier {
        StaticCostModifier::FilteredSpellAdjustment {
            payer,
            predicate,
            words,
            bound,
            generic,
            increase,
            ..
        } => cost_spell_filter::matches_face_down(
            engine,
            object,
            &Filter {
                source,
                payer,
                predicate,
                words,
                bound,
                number: None,
            },
            caster,
        )
        .then_some((generic, increase)),
        StaticCostModifier::SpellReduction { generic } => controls().then_some((generic, false)),
        // A face-down spell is colorless (rule 708.2a).
        StaticCostModifier::FilteredSpellReduction {
            card_types,
            colors,
            generic,
        } => (controls()
            && colors.is_none_or(|colors| colors.bits() == 0)
            && engine.spell_types_match(spell.type_line(), card_types))
        .then_some((generic, false)),
        StaticCostModifier::FilteredSpellIncrease {
            payer,
            card_types,
            exclude,
            generic,
        } => {
            let pays = match payer {
                SpellCostPayer::Any => true,
                SpellCostPayer::SourceController => controls(),
                SpellCostPayer::Opponent => engine.controller(source).is_some_and(|controller| {
                    engine
                        .rules_query()
                        .players_are_opponents(controller, caster)
                }),
                SpellCostPayer::Nonactive => engine.active_player() != Some(caster),
                SpellCostPayer::SourceAttachedPlayer => {
                    engine.rules_query().attached_player(source) == Some(caster)
                }
            };
            (pays && engine.spell_types_match(spell.type_line(), card_types) != exclude)
                .then_some((generic, true))
        }
        StaticCostModifier::SpellChosenCardTypeReduction { generic } => {
            super::cost_chosen_card_type::matches(engine, source, spell.type_line(), Some(caster))
                .then_some((generic, false))
        }
        // The spell has no color, subtype or target, is no instant or sorcery
        // and has no mana cost or text of its card. The other changes are of
        // abilities and of turning a permanent face up.
        StaticCostModifier::SpellGraveyardNameReduction { .. }
        | StaticCostModifier::SpellChosenColorReduction { .. }
        | StaticCostModifier::Spell { .. }
        | StaticCostModifier::SpellColored { .. }
        | StaticCostModifier::InstantSorcerySpellReduction { .. }
        | StaticCostModifier::SpellSubtypeReduction { .. }
        | StaticCostModifier::SpellTargetReduction { .. }
        | StaticCostModifier::SpellSacrificeSwampPerBlackManaSymbol
        | StaticCostModifier::CommanderSpellReductionPerCast
        | StaticCostModifier::SelfSpellReductionIfControlsSubtype { .. }
        | StaticCostModifier::SelfSpellReductionIfOpponentCounters { .. }
        | StaticCostModifier::SelfSpellReductionByCount { .. }
        | StaticCostModifier::SelfSpellReductionIfBargained { .. }
        | StaticCostModifier::SelfSpellReductionIfControllerAttacked { .. }
        | StaticCostModifier::SelfSpellReductionIfTargetsTappedCreature { .. }
        | StaticCostModifier::SelfSpellReductionIfCondition { .. }
        | StaticCostModifier::SelfSpellReductionIfTargetMatches { .. }
        | StaticCostModifier::SelfSpellIncreaseIfTargetMatches { .. }
        | StaticCostModifier::MorphCostIncrease { .. }
        | StaticCostModifier::ActivationAdjustment { .. }
        | StaticCostModifier::ActivatedAbility { .. }
        | StaticCostModifier::ControllerNonmanaActivationReduction { .. }
        | StaticCostModifier::ActivatedAbilitySacrificeSwampPerBlackManaSymbol => None,
    }
}
