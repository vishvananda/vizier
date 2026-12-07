//! Render a typed search instruction and its independent result consumers.
use super::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityTrait, DefinitionCatalog,
    RulesTextErrorKind, RulesTextToken, TermCase, TokenBuilder, ability_activation_prefix,
    activation_suffix, invalid, quantity, render_steps,
};
use crate::bound_library_search::{
    self, DecodedSearch, ManaValueBound, ManaValueFilter, SearchFilter, SearchQuantity,
    SubtypeFilter,
};
use vizier_rules::{IntegerComparison, Operation, Program, QueryKind, Register, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    program: &Program,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let optional = ability.traits.contains(&AbilityTrait::OptionalResolution);
    let decoded = bound_library_search::decode(catalog, program).ok_or_else(invalid)?;
    if optional && ability.kind != AbilityKind::Triggered {
        return Err(invalid());
    }
    let target = match (decoded.players.target, ability.targets.as_slice()) {
        (None, []) => None,
        (Some(_), [target]) => Some(match target.predicate {
            crate::TargetPredicate::Player => "target player",
            crate::TargetPredicate::OpponentPlayer => "target opponent",
            _ => return Err(invalid()),
        }),
        _ => return Err(invalid()),
    };
    let mut output = TokenBuilder::default();
    match ability.kind {
        AbilityKind::Spell => search_verb(&mut output, &decoded, target),
        AbilityKind::Activated => {
            output.extend(ability_activation_prefix(catalog, face, ability)?);
            search_verb(&mut output, &decoded, target);
        }
        AbilityKind::Triggered => {
            let trigger = ability
                .trigger
                .as_deref()
                .filter(|trigger| crate::card_shape::is_source_entry_trigger(trigger))
                .ok_or_else(invalid)?;
            super::super::trigger_render::append_simple_trigger_prefix(
                &mut output,
                catalog,
                face,
                ability,
                trigger,
            )?;
            output.text(if optional {
                ", you may search your library for"
            } else {
                ", search your library for"
            });
        }
        AbilityKind::Static => return Err(invalid()),
    }
    render_body(&mut output, catalog, &decoded)?;
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

pub(in crate::rules_text) fn render_mode(
    catalog: &DefinitionCatalog,
    program: &Program,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let decoded = bound_library_search::decode(catalog, program).ok_or_else(invalid)?;
    if decoded.players.target.is_some() {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text("Search your library for");
    render_body(&mut output, catalog, &decoded)?;
    Ok(output.finish())
}

fn search_verb(output: &mut TokenBuilder, search: &DecodedSearch<'_>, target: Option<&str>) {
    let players = search.players;
    match target {
        Some(target)
            if players.chooser == players.controller && players.owner != players.controller =>
        {
            output.text(format!("Search {target}'s library for"));
        }
        Some(target) if players.chooser != players.controller => {
            let library = if players.owner == players.chooser {
                "their"
            } else {
                "your"
            };
            let mut sentence = target.to_owned();
            sentence
                .get_mut(..1)
                .expect("target phrase starts with ASCII")
                .make_ascii_uppercase();
            output.text(format!("{sentence} searches {library} library for"));
        }
        _ => output.text("Search your library for"),
    }
}

fn render_body(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    search: &DecodedSearch<'_>,
) -> Result<(), RulesTextErrorKind> {
    render_filter(
        output,
        catalog,
        &search.filter,
        !matches!(search.quantity, SearchQuantity::Fixed),
    );
    render_steps(
        output,
        search.players,
        search.objects,
        search.effects,
        search.filter.maximum,
    )?;
    output.text(".");
    if let SearchQuantity::CountObjects(operations) = search.quantity {
        render_object_count(output, catalog, search, operations)?;
    }
    Ok(())
}

fn render_object_count(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    search: &DecodedSearch<'_>,
    operations: &[Operation],
) -> Result<(), RulesTextErrorKind> {
    let players = search.players;
    let (selection, controller) = [Some(players.controller), players.target]
        .into_iter()
        .flatten()
        .find_map(|player| decode_object_count(operations, player))
        .ok_or_else(invalid)?;
    output.text(" X is the number of");
    if let Some(tapped) = selection.tapped {
        output.text(if tapped { " tapped" } else { " untapped" });
    }
    if let [kind] = selection.types.as_slice() {
        output.text(format!(" {}s", kind.oracle_name().to_lowercase()));
    } else if selection.types.is_empty() {
        output.text(" permanents");
    } else {
        return Err(invalid());
    }
    for (index, (name, included)) in selection.subtypes.iter().enumerate() {
        if !included {
            return Err(invalid());
        }
        output.text(if index == 0 {
            " with subtype "
        } else {
            " and subtype "
        });
        if let Some(subtype) = catalog.registries.subtypes.id_for(name) {
            output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
        } else {
            output.text(name);
        }
    }
    output.text(if !selection.controlled() {
        " on the battlefield."
    } else if controller == players.controller {
        " you control."
    } else {
        " that player controls."
    });
    Ok(())
}

fn decode_object_count(
    mut operations: &[Operation],
    controller: Register,
) -> Option<(super::super::object_set_decode::Selection, Register)> {
    let (selection, objects) =
        super::super::object_set_decode::counted_selection(&mut operations, controller)?;
    let [
        Operation::Query {
            out,
            kind: QueryKind::ObjectSetSize,
            inputs,
        },
    ] = operations
    else {
        return None;
    };
    (inputs.as_slice() == [objects]
        && out.value_type == ValueType::Int
        && selection.color.is_none()
        && !selection.nontoken
        && selection.expansion.is_none()
        && !selection.opponents())
    .then_some((selection, controller))
}

fn render_filter(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    filter: &SearchFilter,
    computed: bool,
) {
    if !computed
        && filter.maximum == 1
        && !filter.policy.require_count
        && filter.card_types == crate::RegionCardType::PERMANENT_MASK
        && !filter.exclude_card_types
        && filter.supertype.is_none()
        && let Some(SubtypeFilter::AnyOf(names)) = &filter.subtypes
        && let [name] = names.as_slice()
    {
        quantity(output, name, filter.maximum);
        output.text(" ");
        render_subtype(output, catalog, name);
        output.text(" permanent card");
        render_qualifiers(output, catalog, filter);
        return;
    }
    let types = filter
        .card_types()
        .map(|kind| {
            let kind = kind.oracle_name().to_lowercase();
            if filter.exclude_card_types {
                format!("non{kind}")
            } else {
                kind
            }
        })
        .collect::<Vec<_>>();
    let qualifier = filter.supertype.map(|kind| {
        let kind = kind.oracle_name().to_lowercase();
        if filter.exclude_supertype {
            format!("non{kind}")
        } else {
            kind
        }
    });
    let names = match &filter.subtypes {
        Some(SubtypeFilter::AnyOf(names)) => names.as_slice(),
        Some(SubtypeFilter::BasicLandType) | None => &[],
    };
    let first = qualifier
        .as_ref()
        .or_else(|| types.first())
        .or_else(|| names.first())
        .map_or("card", String::as_str);
    if computed {
        output.text(if filter.policy.require_count {
            " X"
        } else {
            " up to X"
        });
    } else if filter.policy.require_count && filter.maximum > 1 {
        output.text(" ");
        output.token(super::super::fragments::number(
            i64::from(filter.maximum),
            super::NumberStyle::Word,
        ));
    } else if !filter.policy.require_count
        && filter.maximum == 1
        && filter.card_types == 0
        && filter.supertype.is_none()
        && filter.subtypes.is_none()
        && filter.names.is_none()
        && filter.mana_value.is_none()
    {
        output.text(" up to one");
    } else {
        quantity(output, first, filter.maximum);
    }
    if let Some(qualifier) = qualifier {
        output.text(format!(" {qualifier}"));
    }
    if !types.is_empty() {
        output.text(format!(" {}", types.join(" or ")));
    }
    let card_word = if filter.maximum == 1 {
        " card"
    } else {
        " cards"
    };
    if matches!(filter.subtypes, Some(SubtypeFilter::BasicLandType)) {
        output.text(card_word);
        output.text(" with a basic land type");
        render_qualifiers(output, catalog, filter);
        return;
    }
    let has_typed_subtypes = !types.is_empty() && !names.is_empty();
    if has_typed_subtypes {
        output.text(card_word);
        output.text(" with subtype");
    }
    for (index, name) in names.iter().enumerate() {
        output.text(match (index, names.len()) {
            (0, _) => " ",
            (1, 2) => " or ",
            (index, count) if index + 1 == count => ", or ",
            _ => ", ",
        });
        render_subtype(output, catalog, name);
    }
    if !has_typed_subtypes {
        output.text(card_word);
    }
    render_qualifiers(output, catalog, filter);
}

fn render_subtype(output: &mut TokenBuilder, catalog: &DefinitionCatalog, name: &str) {
    if let Some(subtype) = catalog.registries.subtypes.id_for(name) {
        output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
    } else {
        output.text(name);
    }
}

fn render_qualifiers(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    filter: &SearchFilter,
) {
    if let Some(test) = &filter.mana_value {
        render_mana_value(output, test);
    }
    super::super::fragments::append_card_names(output, catalog, filter.names.as_ref());
}

fn render_mana_value(output: &mut TokenBuilder, filter: &ManaValueFilter) {
    output.text(" with mana value ");
    let connector = if filter.any { " or " } else { " and " };
    for (index, test) in filter.comparisons.iter().enumerate() {
        if index > 0 {
            output.text(connector);
        }
        output.text(match test.comparison {
            IntegerComparison::Equal
            | IntegerComparison::LessThanOrEqual
            | IntegerComparison::GreaterThanOrEqual => "",
            IntegerComparison::NotEqual => "other than ",
            IntegerComparison::LessThan => "less than ",
            IntegerComparison::GreaterThan => "greater than ",
        });
        match test.bound {
            ManaValueBound::Constant(value) => output.text(value.to_string()),
            ManaValueBound::ChosenX => output.text("X"),
        }
        match test.comparison {
            IntegerComparison::LessThanOrEqual => output.text(" or less"),
            IntegerComparison::GreaterThanOrEqual => output.text(" or greater"),
            IntegerComparison::Equal
            | IntegerComparison::NotEqual
            | IntegerComparison::LessThan
            | IntegerComparison::GreaterThan => {}
        }
    }
}
