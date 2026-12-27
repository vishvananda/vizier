use vizier_content_magic::{
    AbilityDefId, BasicLandType, ManaColor, ResolutionPermanentSelectionDefinition,
    StaticRestriction, TargetPredicate, UntapRestrictionSubject,
};

use super::evaluator::{ChosenSourceFilter, ProgramCapture, ProgramCaptureValue, ProgramEffect};
use super::query::RulesQuery;
use crate::state::{Color, ObjectReference, TextWordSubstitution};

pub(super) fn substitutions<'a>(
    engine: impl Into<super::query::RulesQuery<'a>>,
    source: &ObjectReference,
) -> Vec<TextWordSubstitution> {
    let engine = engine.into();
    match source {
        ObjectReference::Live(object) => {
            if engine.magic_state().effects().is_empty() {
                return Vec::new();
            }
            engine
                .current_characteristics_shared(*object)
                .map(|current| current.text_substitutions.clone())
                .unwrap_or_default()
        }
        ObjectReference::LastKnown(last_known) => engine
            .last_known(*last_known)
            .map(|snapshot| snapshot.characteristics.text_substitutions.clone())
            .unwrap_or_default(),
    }
}

pub(super) fn ability_substitutions(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    ability: AbilityDefId,
) -> Vec<TextWordSubstitution> {
    let Some(object) = query.reference_object(source) else {
        return Vec::new();
    };
    let intrinsic = super::effective_ability_identity::intrinsic_ability_ids(
        query.pack.catalog(),
        &object.representation,
    );
    if !intrinsic.is_some_and(|ids| ids.contains(&ability)) {
        return Vec::new();
    }
    substitutions(query, source)
}

pub(super) fn ability_predicate<'a>(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    ability: AbilityDefId,
    predicate: &'a TargetPredicate,
) -> std::borrow::Cow<'a, TargetPredicate> {
    let substitutions = ability_substitutions(query, source, ability);
    if substitutions.is_empty() {
        std::borrow::Cow::Borrowed(predicate)
    } else {
        std::borrow::Cow::Owned(predicate_with_substitutions(
            query.pack,
            predicate,
            substitutions,
        ))
    }
}

pub(super) fn permanent_selection<'a>(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    ability: AbilityDefId,
    selection: &'a ResolutionPermanentSelectionDefinition,
) -> std::borrow::Cow<'a, ResolutionPermanentSelectionDefinition> {
    if selection.color.is_none() && selection.required_subtypes.is_empty() {
        return std::borrow::Cow::Borrowed(selection);
    }
    let mut effective = std::borrow::Cow::Borrowed(selection);
    for substitution in ability_substitutions(query, source, ability) {
        match substitution {
            TextWordSubstitution::Color { from, to }
                if effective.color == Some(color_to_mana(from)) =>
            {
                effective.to_mut().color = Some(color_to_mana(to));
            }
            TextWordSubstitution::BasicLandType { from, to } => {
                if let Some((from, to)) = basic_land_subtype_ids(query.pack, from, to)
                    && effective.required_subtypes.contains(&from)
                {
                    substitute_subtypes(&mut effective.to_mut().required_subtypes, from, to);
                }
            }
            TextWordSubstitution::Color { .. } => {}
        }
    }
    effective
}

pub(super) fn target_predicate<'a, 'p>(
    engine: impl Into<RulesQuery<'a>>,
    source: &ObjectReference,
    predicate: &'p TargetPredicate,
) -> std::borrow::Cow<'p, TargetPredicate> {
    let engine = engine.into();
    let substitutions = substitutions(engine, source);
    if substitutions.is_empty() {
        std::borrow::Cow::Borrowed(predicate)
    } else {
        std::borrow::Cow::Owned(predicate_with_substitutions(
            engine.pack,
            predicate,
            substitutions,
        ))
    }
}

fn predicate_with_substitutions(
    pack: &crate::CardPack,
    predicate: &TargetPredicate,
    substitutions: Vec<TextWordSubstitution>,
) -> TargetPredicate {
    let mut predicate = predicate.clone();
    for substitution in substitutions {
        match substitution {
            TextWordSubstitution::Color { from, to } => {
                substitute_predicate_color(&mut predicate, color_to_mana(from), color_to_mana(to));
            }
            TextWordSubstitution::BasicLandType { from, to } => {
                substitute_predicate_land(pack, &mut predicate, from, to);
            }
        }
    }
    predicate
}

pub(super) fn program_effects<'a>(
    engine: impl Into<RulesQuery<'a>>,
    source: &ObjectReference,
    effects: &mut [ProgramEffect],
) {
    let engine = engine.into();
    for substitution in substitutions(engine, source) {
        for effect in effects.iter_mut() {
            substitute_program_effect(engine.pack, effect, substitution);
        }
    }
}

pub(super) fn stack_program_effects(
    query: RulesQuery<'_>,
    stack: &crate::state::StackAbilityState,
    definition: &vizier_content_magic::AbilityDefinition,
    effects: &mut [ProgramEffect],
) {
    let source = if stack.kind == crate::state::StackAbilityKind::Activated
        && super::activation::token_text_uses_grant(query.pack.catalog(), definition)
        && let Some(crate::state::TypedValue::Object(grant)) = stack.captured.last()
    {
        grant
    } else {
        &stack.source
    };
    program_effects(query, source, effects);
}

pub(super) fn basic_land_type<'a>(
    engine: impl Into<super::query::RulesQuery<'a>>,
    source: &ObjectReference,
    land_type: BasicLandType,
) -> BasicLandType {
    crate::state::substitute_basic_land_type(land_type, &substitutions(engine, source))
}

pub(super) fn mana_color_word(
    engine: RulesQuery<'_>,
    source: &ObjectReference,
    mut color: ManaColor,
) -> ManaColor {
    for substitution in substitutions(engine, source) {
        if let TextWordSubstitution::Color { from, to } = substitution
            && color == color_to_mana(from)
        {
            color = color_to_mana(to);
        }
    }
    color
}

pub(super) fn static_cost_modifier<'a>(
    mut modifier: vizier_content_magic::StaticCostModifier<'a>,
    substitutions: &[TextWordSubstitution],
) -> vizier_content_magic::StaticCostModifier<'a> {
    use vizier_content_magic::StaticCostModifier;

    if let StaticCostModifier::FilteredSpellReduction {
        colors: Some(colors),
        ..
    } = &mut modifier
    {
        *colors =
            vizier_content_magic::ColorSet::from_bits(color_bits(colors.bits(), substitutions))
                .expect("substituting color words preserves color bits");
    }
    // Spell filters contain color words. The colored cost itself is made
    // of mana symbols and is unaffected by a text-changing effect.
    if let StaticCostModifier::Spell { color, .. }
    | StaticCostModifier::SpellColored {
        spell_color: color, ..
    } = &mut modifier
    {
        for &substitution in substitutions {
            if let TextWordSubstitution::Color { from, to } = substitution
                && *color == color_to_mana(from)
            {
                *color = color_to_mana(to);
            }
        }
    }
    modifier
}

pub(super) fn static_restriction<'a>(
    engine: impl Into<super::query::RulesQuery<'a>>,
    source: &ObjectReference,
    mut restriction: StaticRestriction,
) -> StaticRestriction {
    match &mut restriction {
        StaticRestriction::CantAttackUnlessDefenderControlsBasicLand { land_type }
        | StaticRestriction::DoesNotUntapDuringControllersUntapStep {
            subject: UntapRestrictionSubject::PermanentTypeAndBasicLandType { land_type, .. },
        } => {
            *land_type = basic_land_type(engine, source, *land_type);
        }
        StaticRestriction::DoesNotUntapDuringControllersUntapStep {
            subject: UntapRestrictionSubject::PermanentTypeAndColor { color, .. },
        }
        | StaticRestriction::CantBlockAttackerColorPowerAtLeast { color, .. } => {
            *color = mana_color_word(engine.into(), source, *color);
        }
        StaticRestriction::DamageSourceColorOverride { colors } => {
            let query = engine.into();
            for color in colors {
                *color = mana_color_word(query, source, *color);
            }
        }
        _ => {}
    }
    restriction
}

fn substitute_predicate_color(predicate: &mut TargetPredicate, from: ManaColor, to: ManaColor) {
    let colors = match predicate {
        TargetPredicate::PermanentColors(colors)
        | TargetPredicate::PermanentTypeColors { colors, .. }
        | TargetPredicate::SpellColors(colors)
        | TargetPredicate::SpellOrPermanentColors(colors)
        | TargetPredicate::SpellOrPermanentColorsConditional(colors)
        | TargetPredicate::SpellOrCreatureColors(colors) => Some(colors),
        TargetPredicate::PermanentCharacteristics {
            excluded_colors, ..
        } => Some(excluded_colors),
        _ => None,
    };
    if let Some(colors) = colors {
        for color in colors.iter_mut() {
            if *color == from {
                *color = to;
            }
        }
        colors.sort_unstable();
        colors.dedup();
    }
    if let TargetPredicate::PermanentCharacteristics {
        required_colors,
        excluded_colors,
        ..
    } = predicate
    {
        for colors in [required_colors, excluded_colors] {
            for color in colors.iter_mut() {
                if *color == from {
                    *color = to;
                }
            }
            colors.sort_unstable();
            colors.dedup();
        }
    }
}

fn substitute_predicate_land(
    pack: &crate::CardPack,
    predicate: &mut TargetPredicate,
    from: BasicLandType,
    to: BasicLandType,
) {
    let Some((from, to)) = basic_land_subtype_ids(pack, from, to) else {
        return;
    };
    let subtype_lists: &mut [Vec<vizier_content_magic::SubtypeId>] = match predicate {
        TargetPredicate::PermanentSubtypes(subtypes)
        | TargetPredicate::PermanentWithoutSubtypes(subtypes)
        | TargetPredicate::ActivePlayerContinuousCreatureWithoutSubtypes(subtypes) => {
            std::slice::from_mut(subtypes)
        }
        TargetPredicate::PermanentCharacteristics {
            required_subtypes,
            excluded_subtypes,
            ..
        } => {
            substitute_subtypes(required_subtypes, from, to);
            std::slice::from_mut(excluded_subtypes)
        }
        _ => &mut [],
    };
    for subtypes in subtype_lists {
        substitute_subtypes(subtypes, from, to);
    }
}

fn basic_land_subtype_ids(
    pack: &crate::CardPack,
    from: BasicLandType,
    to: BasicLandType,
) -> Option<(
    vizier_content_magic::SubtypeId,
    vizier_content_magic::SubtypeId,
)> {
    let subtypes = &pack.catalog().registries.subtypes;
    Some((
        subtypes.id_for(from.oracle_name())?,
        subtypes.id_for(to.oracle_name())?,
    ))
}

fn substitute_subtypes(
    subtypes: &mut Vec<vizier_content_magic::SubtypeId>,
    from: vizier_content_magic::SubtypeId,
    to: vizier_content_magic::SubtypeId,
) {
    for subtype in subtypes.iter_mut() {
        if *subtype == from {
            *subtype = to;
        }
    }
    subtypes.sort_unstable();
    subtypes.dedup();
}

fn substitute_program_effect(
    pack: &crate::CardPack,
    effect: &mut ProgramEffect,
    substitution: TextWordSubstitution,
) {
    match substitution {
        TextWordSubstitution::BasicLandType { .. } => {}
        TextWordSubstitution::Color { from, to } => match effect {
            ProgramEffect::CreateToken {
                definition,
                creation_colors,
                ..
            } => {
                if let Some(token) = pack.catalog().token(*definition) {
                    let colors = creation_colors.unwrap_or(token.colors);
                    let changed = substitute_color_mask(colors.bits(), from, to);
                    *creation_colors = (changed != token.colors.bits()).then(|| {
                        vizier_content_magic::ColorSet::from_bits(changed)
                            .expect("substitution preserves color bits")
                    });
                }
            }
            ProgramEffect::CreateContinuousEffect {
                ability, captures, ..
            }
            | ProgramEffect::EntryContinuousEffect {
                ability, captures, ..
            } => substitute_continuous_color(pack, *ability, captures, from, to),
            ProgramEffect::CreateChosenSourcePreventionShield {
                filter: ChosenSourceFilter::Color(color_mask),
            }
            | ProgramEffect::ChooseDamageSource {
                filter: ChosenSourceFilter::Color(color_mask),
            } => {
                *color_mask = substitute_color_mask(*color_mask, from, to);
            }
            ProgramEffect::CreateDamageEffect(request) => {
                if let Some(color_mask) = request.chosen_colors_mut() {
                    *color_mask = substitute_color_mask(*color_mask, from, to);
                }
            }
            _ => {}
        },
    }
}

fn substitute_continuous_color(
    pack: &crate::CardPack,
    ability: vizier_content_magic::AbilityDefId,
    captures: &mut [ProgramCapture],
    from: Color,
    to: Color,
) {
    let Some(definition) = pack.catalog().ability(ability) else {
        return;
    };
    let [contribution] = definition.programs.continuous.as_slice() else {
        return;
    };
    let Some(program) = pack.catalog().program(*contribution) else {
        return;
    };
    let Ok(vizier_content_magic::StaticOperation::SetCapturedColor { color_capture, .. }) =
        vizier_content_magic::decode_static_operation(program)
    else {
        return;
    };
    let Some(ProgramCaptureValue::Int(value)) = captures
        .iter_mut()
        .find(|capture| capture.tag == color_capture)
        .map(|capture| &mut capture.value)
    else {
        return;
    };
    if *value == color_to_mana(from) as i64 {
        *value = color_to_mana(to) as i64;
    }
}

/// The runtime color bits of an object predicate's color atom after the
/// source's color word substitutions. The predicate itself is unchanged.
pub(in crate::game) fn color_bits(mut mask: u8, substitutions: &[TextWordSubstitution]) -> u8 {
    for substitution in substitutions {
        if let TextWordSubstitution::Color { from, to } = *substitution {
            mask = substitute_color_mask(mask, from, to);
        }
    }
    mask
}

/// A subtype after the source's basic land type substitutions.
pub(in crate::game) fn subtype_id(
    pack: &crate::CardPack,
    mut subtype: vizier_content_magic::SubtypeId,
    substitutions: &[TextWordSubstitution],
) -> vizier_content_magic::SubtypeId {
    for substitution in substitutions {
        if let TextWordSubstitution::BasicLandType { from, to } = *substitution
            && let Some((from, to)) = basic_land_subtype_ids(pack, from, to)
            && subtype == from
        {
            subtype = to;
        }
    }
    subtype
}

fn substitute_color_mask(mask: u8, from: Color, to: Color) -> u8 {
    let from = color_to_mana(from).runtime_bit();
    let to = color_to_mana(to).runtime_bit();
    if mask & from == 0 {
        mask
    } else {
        (mask & !from) | to
    }
}

pub(super) const fn color_to_mana(color: Color) -> ManaColor {
    match color {
        Color::White => ManaColor::White,
        Color::Blue => ManaColor::Blue,
        Color::Black => ManaColor::Black,
        Color::Red => ManaColor::Red,
        Color::Green => ManaColor::Green,
    }
}

/// Whether `substitution` would change `target`: a word it replaces appears
/// in the target's rules text or type line (CR 612.1), where a word that
/// appears nowhere leaves the object exactly as it was.
///
/// The rules text is compared as the renderer writes it with the
/// substitution appended, which is the engine's own account of the object's
/// text rather than a list of the places a substitution can reach. A land
/// word also reaches the type line, and a landwalk or mana replacement
/// derived from one. Anything that cannot be read -- an object with no
/// derivable characteristics, or text the renderer cannot finish -- counts
/// as a change.
pub(crate) fn changes(
    engine: &super::MagicEngine,
    target: vizier_core::ObjectId,
    substitution: TextWordSubstitution,
) -> bool {
    let Some(state) = engine.state.objects().get(target) else {
        return true;
    };
    let Ok(current) = engine.characteristic_query().derive_shared(target) else {
        return true;
    };
    if let TextWordSubstitution::BasicLandType { from, .. } = substitution {
        let subtype = engine
            .pack
            .catalog()
            .registries
            .subtypes
            .id_for(from.oracle_name());
        if subtype.is_none_or(|subtype| current.type_line.subtypes.contains(&subtype))
            || current.landwalk_land_types.contains(&from.into())
            || current.landwalk_snow_land_types.contains(&from.into())
            || current
                .mana_replacements
                .iter()
                .any(|(land_type, _)| *land_type == from)
        {
            return true;
        }
    }
    let (before, before_complete) = engine.project_characteristic_rules_text(state, &current, None);
    let mut substituted = (*current).clone();
    substituted.text_substitutions.push(substitution);
    let (after, after_complete) =
        engine.project_characteristic_rules_text(state, &substituted, None);
    !(before_complete && after_complete) || before != after
}
