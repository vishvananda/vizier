use crate::{
    AbilitySource, DefinitionCatalog, NumberExpr, PermanentSetColor, PermanentSetCondition,
    PermanentSetController, PermanentSetPredicate, PermanentSetQuantifier, SourceTapCondition,
    TriggerControllerScope, TriggerDefinition,
};

use super::fragments::{TokenBuilder, object_subject};
use super::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken, TermCase};

#[path = "permanent_condition_attached_aura_render.rs"]
mod attached_aura;
#[path = "permanent_condition_attached_type_render.rs"]
mod attached_type;

fn render_ordinary(
    catalog: &DefinitionCatalog,
    condition: &PermanentSetCondition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if let Some(tokens) = render_attached_count(catalog, condition) {
        return Ok(tokens);
    }
    super::lieutenant_render::condition(condition)
        .unwrap_or_else(|| render_other(catalog, condition))
}

fn render_other(
    catalog: &DefinitionCatalog,
    condition: &PermanentSetCondition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if let Some(rendered) = super::controlled_permanent_count_render::render(catalog, condition) {
        return rendered;
    }
    if let Some(rendered) = attached_type::render(catalog, condition) {
        return rendered;
    }
    if let Some(rendered) = attached_aura::render(condition) {
        return rendered;
    }
    if let PermanentSetQuantifier::OpponentCountersAtLeast(threshold) = condition.quantifier {
        if condition.predicate != PermanentSetPredicate::default() || condition.negated {
            return Err(invalid());
        }
        return super::corrupted_render::condition(threshold);
    }
    if let Some(rendered) = super::descend_render::condition(condition) {
        return rendered;
    }
    let predicate = &condition.predicate;
    if let Some(rendered) = super::player_condition_render::render(condition) {
        return rendered;
    }
    if let Some(rendered) = super::storied_render::condition(condition) {
        return rendered;
    }
    if condition.quantifier == PermanentSetQuantifier::SourceControllerHasCitysBlessing {
        return render_citys_blessing(condition);
    }
    if let PermanentSetQuantifier::SourceControllerGraveyardCardTypesAtLeast(count) =
        condition.quantifier
    {
        if condition.negated || *predicate != PermanentSetPredicate::default() || count != 4 {
            return Err(invalid());
        }
        return Ok(vec![RulesTextToken::Text(
            "there are four or more card types among cards in your graveyard".to_owned(),
        )]);
    }
    if let PermanentSetQuantifier::SourceCounterCountExact { counter, count } = condition.quantifier
    {
        return render_source_counter(
            condition,
            counter,
            count,
            false,
            vec![RulesTextToken::Text("this creature".to_owned())],
        );
    }
    if let PermanentSetQuantifier::SourceCounterCountAtLeast { counter, count } =
        condition.quantifier
    {
        return render_source_counter(
            condition,
            counter,
            count,
            true,
            vec![RulesTextToken::Text("this creature".to_owned())],
        );
    }
    if let PermanentSetQuantifier::SourceControllerGraveyardCardCountAtLeast(count) =
        condition.quantifier
    {
        if condition.negated || predicate != &PermanentSetPredicate::default() {
            return Err(invalid());
        }
        let mut output = TokenBuilder::default();
        output.text("there are ");
        output.token(RulesTextToken::Number(NumberToken {
            expression: NumberExpr::Constant(i64::from(count)),
            style: NumberStyle::Word,
        }));
        output.text(" or more cards in your graveyard");
        return Ok(output.finish());
    }
    if condition.quantifier == PermanentSetQuantifier::UniqueMostCommonColor {
        return render_unique_most_common_color(condition);
    }
    let land = catalog.registries.card_types.id_for("Land");
    let snow = catalog.registries.supertypes.id_for("Snow");
    if !condition.negated
        && predicate.card_types.as_slice() == land.as_slice()
        && predicate.required_supertypes.as_slice() == snow.as_slice()
        && predicate.required_subtypes.is_empty()
        && predicate.excluded_subtypes.is_empty()
        && predicate.controller == Some(PermanentSetController::SourceController)
        && predicate.color.is_none()
        && !predicate.nontoken
        && predicate.original_expansion.is_none()
        && !predicate.exclude_source
        && predicate.attached_basic_land_type.is_none()
        && predicate.source_controller_turn.is_none()
    {
        return Ok(vec![RulesTextToken::Text(
            "you control a snow land".to_owned(),
        )]);
    }
    if let Some(land_type) = predicate.attached_basic_land_type {
        if condition.negated
            || !predicate.card_types.is_empty()
            || !predicate.required_supertypes.is_empty()
            || !predicate.required_subtypes.is_empty()
            || !predicate.excluded_subtypes.is_empty()
            || predicate.controller.is_some()
            || predicate.color.is_some()
            || predicate.nontoken
            || predicate.original_expansion.is_some()
            || predicate.exclude_source
            || predicate.source_controller_turn.is_some()
        {
            return Err(invalid());
        }
        let subtype = catalog
            .registries
            .subtypes
            .id_for(land_type.oracle_name())
            .ok_or_else(invalid)?;
        let mut output = TokenBuilder::default();
        output.text("enchanted land is a basic ");
        output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
        return Ok(output.finish());
    }
    if predicate.exclude_source
        || predicate.original_expansion.is_some()
        || !predicate.required_supertypes.is_empty()
        || !predicate.excluded_subtypes.is_empty()
    {
        return Err(invalid());
    }
    let any_player_controls = !condition.negated
        && condition.quantifier == PermanentSetQuantifier::AnyPermanent
        && predicate.controller.is_none()
        && matches!(predicate.color, Some(PermanentSetColor::Constant(_)))
        && predicate.card_types.is_empty()
        && predicate.required_subtypes.is_empty()
        && predicate.source_controller_turn.is_none()
        && !predicate.nontoken;
    let mut output = TokenBuilder::default();
    match predicate.controller {
        None if any_player_controls => output.text("any player controls "),
        None => output.text(if condition.negated {
            "there are "
        } else {
            "there is "
        }),
        Some(PermanentSetController::SourceController) => output.text("you control "),
        Some(PermanentSetController::OpponentOfSourceController) => {
            output.text("an opponent controls ");
        }
        Some(PermanentSetController::SourceChosenPlayer { slot: 0 }) => {
            output.text("the chosen player controls ");
        }
        Some(
            PermanentSetController::SourceChosenPlayer { .. }
            | PermanentSetController::AttachedObjectController,
        ) => return Err(invalid()),
    }
    let noun = noun(catalog, predicate)?;
    output.text(if condition.negated {
        "no "
    } else if starts_with_vowel(catalog, predicate, &noun)? {
        "an "
    } else {
        "a "
    });
    if predicate.nontoken {
        output.text("nontoken ");
    }
    output.extend(super::permanent_condition_color_render::render_color_words(
        predicate.color,
    ));
    for supertype in &predicate.required_supertypes {
        let entry = catalog
            .registries
            .supertypes
            .get(*supertype)
            .ok_or_else(invalid)?;
        output.text(entry.external_id.to_lowercase());
        output.text(" ");
    }
    output.extend(noun);
    if condition.negated
        && catalog
            .registries
            .subtypes
            .id_for("Plains")
            .is_none_or(|plains| predicate.required_subtypes != [plains])
    {
        output.text("s");
    }
    match predicate.color {
        Some(PermanentSetColor::SourceChosenColor { slot: 0 }) => {
            output.text(" of the chosen color");
        }
        Some(PermanentSetColor::SourceChosenColor { .. }) => return Err(invalid()),
        _ => {}
    }
    if predicate.controller.is_none() && !any_player_controls {
        output.text(" on the battlefield");
    }
    Ok(output.finish())
}

pub(super) fn render_for_source(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    condition: &PermanentSetCondition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    match condition.quantifier {
        PermanentSetQuantifier::SourceCounterCountExact { counter, count } => {
            render_source_counter(
                condition,
                counter,
                count,
                false,
                object_subject(catalog, face, false),
            )
        }
        PermanentSetQuantifier::SourceCounterCountAtLeast { counter, count } => {
            render_source_counter(
                condition,
                counter,
                count,
                true,
                object_subject(catalog, face, false),
            )
        }
        _ => render(catalog, condition),
    }
}

pub(super) fn append_state_trigger_prefix(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    trigger: &TriggerDefinition,
) -> Result<(), RulesTextErrorKind> {
    if trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != crate::TriggerSubject::Any
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.step.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.exclude_source
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "permanent-absence state trigger",
        ));
    }
    let Some(crate::TriggerObservationCondition::PermanentSet(condition)) =
        trigger.observation_condition.as_ref()
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "permanent-set absence observation",
        ));
    };
    if trigger.object_filter.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.condition_program.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "permanent-set absence observation",
        ));
    }
    output.text(
        if matches!(
            condition.quantifier,
            PermanentSetQuantifier::SourceCounterCountExact { .. }
                | PermanentSetQuantifier::SourceCounterCountAtLeast { .. }
        ) {
            "Whenever "
        } else {
            "When "
        },
    );
    output.extend(render_for_source(catalog, face, condition)?);
    Ok(())
}

fn render_source_counter(
    condition: &PermanentSetCondition,
    counter: crate::CounterKind,
    count: u32,
    at_least: bool,
    subject: Vec<RulesTextToken>,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if condition.negated || condition.predicate != PermanentSetPredicate::default() {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    if at_least {
        output.text("there are ");
    } else if count == 1 {
        output.text("there is exactly ");
    } else {
        output.text("there are exactly ");
    }
    output.token(RulesTextToken::Number(NumberToken {
        expression: NumberExpr::Constant(i64::from(count)),
        style: NumberStyle::Word,
    }));
    output.text(if at_least { " or more " } else { " " });
    output.token(RulesTextToken::Counter(counter));
    if count != 1 {
        output.text("s");
    }
    output.text(" on ");
    output.extend(subject);
    Ok(output.finish())
}

/// A color comparison reads as "the chosen color is the most common color
/// among nontoken permanents the chosen player controls but isn't tied for
/// most common", built from the parts of the compared set.
fn render_unique_most_common_color(
    condition: &PermanentSetCondition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let predicate = &condition.predicate;
    if condition.quantifier == PermanentSetQuantifier::SourceControllerCelebration {
        if *predicate != PermanentSetPredicate::default() || condition.negated {
            return Err(invalid());
        }
        return Ok(vec![RulesTextToken::Text(
            "two or more nonland permanents entered the battlefield under your control this turn"
                .to_owned(),
        )]);
    }
    if let Some(rendered) = super::storied_render::condition(condition) {
        return rendered;
    }
    if condition.quantifier == PermanentSetQuantifier::SourceControllerHasCitysBlessing {
        if *predicate != PermanentSetPredicate::default() {
            return Err(invalid());
        }
        return Ok(vec![RulesTextToken::Text(
            if condition.negated {
                "you don't have the city's blessing"
            } else {
                "you have the city's blessing"
            }
            .to_owned(),
        )]);
    }
    if !predicate.card_types.is_empty()
        || !predicate.required_supertypes.is_empty()
        || !predicate.required_subtypes.is_empty()
        || !predicate.excluded_subtypes.is_empty()
        || predicate.original_expansion.is_some()
        || predicate.exclude_source
        || !predicate.nontoken
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    match predicate.color {
        Some(PermanentSetColor::SourceChosenColor { slot: 0 }) => output.text("the chosen color"),
        Some(PermanentSetColor::Constant(color)) => {
            output.token(RulesTextToken::Color(color, TermCase::Lowercase));
        }
        _ => return Err(invalid()),
    }
    output.text(if condition.negated {
        " isn't the most common color among nontoken permanents "
    } else {
        " is the most common color among nontoken permanents "
    });
    match predicate.controller {
        Some(PermanentSetController::SourceChosenPlayer { slot: 0 }) => {
            output.text("the chosen player controls");
        }
        Some(PermanentSetController::SourceController) => output.text("you control"),
        _ => return Err(invalid()),
    }
    output.text(if condition.negated {
        " or is tied for most common"
    } else {
        " but isn't tied for most common"
    });
    Ok(output.finish())
}

fn noun(
    catalog: &DefinitionCatalog,
    predicate: &PermanentSetPredicate,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if let [subtype] = predicate.required_subtypes.as_slice() {
        if predicate.card_types.as_slice()
            == catalog.registries.card_types.id_for("Land").as_slice()
        {
            return Ok(vec![RulesTextToken::Subtype(*subtype, TermCase::Canonical)]);
        }
        if predicate.card_types.as_slice()
            == catalog.registries.card_types.id_for("Creature").as_slice()
        {
            return Ok(vec![RulesTextToken::Subtype(*subtype, TermCase::Canonical)]);
        }
        if predicate.card_types.as_slice()
            == catalog.registries.card_types.id_for("Artifact").as_slice()
        {
            return Ok(vec![RulesTextToken::Subtype(
                *subtype,
                TermCase::Capitalized,
            )]);
        }
        return Err(invalid());
    }
    if !predicate.required_subtypes.is_empty() {
        return Err(invalid());
    }
    if !predicate.required_supertypes.is_empty() {
        return Err(invalid());
    }
    match predicate.card_types.as_slice() {
        [] => Ok(vec![RulesTextToken::Text("permanent".to_owned())]),
        [ty] => Ok(vec![RulesTextToken::CardType(*ty, TermCase::Lowercase)]),
        _ => Err(invalid()),
    }
}

fn starts_with_vowel(
    catalog: &DefinitionCatalog,
    predicate: &PermanentSetPredicate,
    noun: &[RulesTextToken],
) -> Result<bool, RulesTextErrorKind> {
    if predicate.nontoken
        || matches!(
            predicate.color,
            Some(PermanentSetColor::Constant(_) | PermanentSetColor::AnyOfTwo(_, _))
        )
    {
        return Ok(false);
    }
    let name = match noun {
        [RulesTextToken::Subtype(id, _)] => {
            &catalog
                .registries
                .subtypes
                .get(*id)
                .ok_or_else(invalid)?
                .external_id
        }
        [RulesTextToken::CardType(id, _)] => {
            &catalog
                .registries
                .card_types
                .get(*id)
                .ok_or_else(invalid)?
                .external_id
        }
        [RulesTextToken::Text(text)] => text,
        _ => return Err(invalid()),
    };
    Ok(name.starts_with(['a', 'e', 'i', 'o', 'u', 'A', 'E', 'I', 'O', 'U']))
}

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("renderable permanent-set condition")
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    condition: &PermanentSetCondition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    super::infusion_render::condition(condition)
        .unwrap_or_else(|| render_ordinary(catalog, condition))
}

fn render_attached_count(
    catalog: &DefinitionCatalog,
    condition: &PermanentSetCondition,
) -> Option<Vec<RulesTextToken>> {
    let creature = catalog.registries.card_types.id_for("Creature")?;
    let expected = PermanentSetPredicate {
        card_types: vec![creature],
        controller: Some(PermanentSetController::AttachedObjectController),
        ..PermanentSetPredicate::default()
    };
    (condition.quantifier == PermanentSetQuantifier::CountAtLeast(2)
        && condition.negated
        && condition.predicate == expected)
        .then(|| {
            vec![RulesTextToken::Text(
                "its controller controls no other creatures".to_owned(),
            )]
        })
}

fn render_citys_blessing(
    condition: &PermanentSetCondition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if condition.predicate != PermanentSetPredicate::default() {
        return Err(invalid());
    }
    Ok(vec![RulesTextToken::Text(
        if condition.negated {
            "you don't have the city's blessing"
        } else {
            "you have the city's blessing"
        }
        .to_owned(),
    )])
}
