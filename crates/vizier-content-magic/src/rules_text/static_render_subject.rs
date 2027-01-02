pub(super) fn static_subject(
    catalog: &DefinitionCatalog,
    selector: Option<&StaticSelectorDefinition>,
    capitalized: bool,
) -> Result<(Vec<RulesTextToken>, bool), RulesTextErrorKind> {
    static_subject_with_types(catalog, selector, capitalized, false)
}

pub(super) fn static_subject_with_types(
    catalog: &DefinitionCatalog,
    selector: Option<&StaticSelectorDefinition>,
    capitalized: bool,
    include_types: bool,
) -> Result<(Vec<RulesTextToken>, bool), RulesTextErrorKind> {
    static_quantified_subject(catalog, selector, capitalized, include_types, false)
}

pub(super) fn static_each_subject(
    catalog: &DefinitionCatalog,
    selector: &StaticSelectorDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    static_quantified_subject(catalog, Some(selector), true, false, true).map(|(tokens, _)| tokens)
}

fn static_quantified_subject(
    catalog: &DefinitionCatalog,
    selector: Option<&StaticSelectorDefinition>,
    capitalized: bool,
    include_types: bool,
    each: bool,
) -> Result<(Vec<RulesTextToken>, bool), RulesTextErrorKind> {
    use crate::StaticObjectFilter;
    let selector = selector.ok_or(RulesTextErrorKind::InvalidProgramShape(
        "static contribution selector",
    ))?;
    // No phrase states the shared predicate, and a subject without it would
    // name more objects than the ability affects.
    if selector.predicate.is_some() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "static predicate subject",
        ));
    }
    let mut output = TokenBuilder::default();
    let each = each || matches!(selector.object_filter, Some(StaticObjectFilter::Counter(_)));
    if selector.object_relation == StaticObjectRelation::PairedWithSource {
        if selector.controller != StaticControllerScope::Any
            || selector.permanent_types.len() != 1
            || !selector.subtypes.is_empty()
            || selector.color.is_some()
            || selector.tapped.is_some()
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "paired creature selector",
            ));
        }
        output.text(
            "As long as this creature is paired with another creature, each of those creatures",
        );
        return Ok((output.finish(), true));
    }
    if selector.object_relation == StaticObjectRelation::ChosenObject {
        output.text(if capitalized { "The " } else { "the " });
        output.text("chosen creature");
        return Ok((output.finish(), true));
    }
    if selector.object_relation == StaticObjectRelation::Source {
        output.text(if capitalized { "This " } else { "this " });
        append_selector_noun_with_types(
            catalog,
            &mut output,
            selector,
            false,
            false,
            include_types,
        )?;
        return Ok((output.finish(), true));
    }
    if selector.object_relation == StaticObjectRelation::AttachedToSource {
        append_attached_subject(catalog, &mut output, selector, capitalized, include_types)?;
        return Ok((output.finish(), true));
    }
    if selector.object_relation == StaticObjectRelation::EnchantedByAnyAura {
        let creature = catalog
            .registries
            .card_types
            .id_for("Creature")
            .ok_or(RulesTextErrorKind::InvalidProgramShape("creature selector"))?;
        if selector.permanent_types.as_slice() != [creature]
            || !selector.excluded_permanent_types.is_empty()
            || !selector.subtypes.is_empty()
            || selector.supertype.is_some()
            || selector.color.is_some()
            || selector.color_negated
            || selector.controller != StaticControllerScope::SourceController
            || selector.tapped.is_some()
            || selector.source_tapped.is_some()
            || selector.object_filter.is_some()
            || selector.predicate.is_some()
            || selector.attacking
            || selector.blocking
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "enchanted creature selector",
            ));
        }
        output.text(if capitalized {
            "Creatures"
        } else {
            "creatures"
        });
        output.text(" you control that are enchanted");
        return Ok((output.finish(), false));
    }
    if each {
        output.text(if capitalized { "Each " } else { "each " });
    }
    if matches!(
        selector.object_relation,
        StaticObjectRelation::OtherThanSource
            | StaticObjectRelation::OtherNontokenThanSource
            | StaticObjectRelation::OtherTokenThanSource
    ) {
        output.text(if capitalized && output.is_empty() {
            "Other "
        } else {
            "other "
        });
    }
    if matches!(
        selector.object_relation,
        StaticObjectRelation::Nontoken | StaticObjectRelation::OtherNontokenThanSource
    ) {
        output.text(if capitalized && output.is_empty() {
            "Nontoken "
        } else {
            "nontoken "
        });
    }
    if selector.object_relation == StaticObjectRelation::EquippedByAnyEquipment {
        output.text(if capitalized && output.is_empty() {
            "Equipped "
        } else {
            "equipped "
        });
    }
    if selector.object_filter == Some(StaticObjectFilter::Modified) {
        output.text(if capitalized && output.is_empty() {
            "Modified "
        } else {
            "modified "
        });
    }
    if let Some(StaticObjectFilter::State(fact)) = selector.object_filter
        && state_suffix(fact).is_none()
    {
        let mut word = state_adjective(fact)?.to_owned();
        if capitalized && output.is_empty() {
            word[..1].make_ascii_uppercase();
        }
        output.text(word);
    }
    if let Some(tapped) = selector.tapped {
        output.text(match (tapped, capitalized && output.is_empty()) {
            (true, true) => "Tapped ",
            (false, true) => "Untapped ",
            (true, false) => "tapped ",
            (false, false) => "untapped ",
        });
    }
    if selector.attacking {
        output.text(if capitalized && output.is_empty() {
            "Attacking "
        } else {
            "attacking "
        });
    }
    if let Some(color) = selector.color {
        if selector.color_negated {
            output.text(if output.is_empty() && capitalized {
                "Non"
            } else {
                "non"
            });
        }
        output.token(RulesTextToken::Color(
            color,
            if !selector.color_negated && output.is_empty() && capitalized {
                TermCase::Capitalized
            } else {
                TermCase::Lowercase
            },
        ));
        output.text(" ");
    }
    if let Some(supertype) = selector.supertype {
        let entry = catalog.registries.supertypes.get(supertype).ok_or(
            RulesTextErrorKind::InvalidProgramShape("static selector supertype"),
        )?;
        output.text(if capitalized && output.is_empty() {
            entry.external_id.clone()
        } else {
            entry.external_id.to_lowercase()
        });
        output.text(" ");
    }
    for excluded in &selector.excluded_permanent_types {
        output.text("non");
        output.token(RulesTextToken::CardType(*excluded, TermCase::Lowercase));
        output.text(" ");
    }
    append_selector_noun_with_types(
        catalog,
        &mut output,
        selector,
        !each,
        capitalized && !each,
        include_types,
    )?;
    match selector.controller {
        StaticControllerScope::Any => {}
        StaticControllerScope::SourceController => output.text(" you control"),
        StaticControllerScope::EnchantedPlayer => output.text(" enchanted player controls"),
        StaticControllerScope::OpponentOfSourceController => {
            output.text(" your opponents control");
        }
    }
    if selector.object_relation == StaticObjectRelation::ChosenCreatureType {
        output.text(" of the chosen type");
    }
    if selector.object_relation == StaticObjectRelation::ChosenColor {
        output.text(" of the chosen color");
    }
    match selector.object_filter {
        Some(StaticObjectFilter::AnyCounter) => output.text(if each {
            " with a counter on it"
        } else {
            " with counters on them"
        }),
        Some(StaticObjectFilter::Counter(kind)) => {
            output.text(" with a ");
            output.token(RulesTextToken::Counter(kind));
            output.text(" on it");
        }
        Some(StaticObjectFilter::HasToxic) => output.text(" with toxic"),
        Some(StaticObjectFilter::AttackingLastChosenPlayer) => {
            output.text(" attacking the last chosen player");
        }
        Some(StaticObjectFilter::HasKeyword(keyword)) => {
            output.text(" with ");
            output.text(keyword.oracle_name().to_ascii_lowercase());
        }
        Some(StaticObjectFilter::State(fact)) => {
            if let Some(words) = state_suffix(fact) {
                output.text(words);
            }
        }
        Some(StaticObjectFilter::Modified) | None => {}
    }
    Ok((output.finish(), each))
}

/// The words after the noun of a state that compares two characteristics.
const fn state_suffix(fact: vizier_rules::ObjectStateFact) -> Option<&'static str> {
    if matches!(fact, vizier_rules::ObjectStateFact::PowerBelowToughness) {
        Some(" with toughness greater than power")
    } else if matches!(fact, vizier_rules::ObjectStateFact::PowerEqualsToughness) {
        Some(" with power equal to toughness")
    } else if matches!(fact, vizier_rules::ObjectStateFact::NoAbilities) {
        Some(" with no abilities")
    } else {
        None
    }
}

/// The word before the noun of a state that a static ability selects by.
fn state_adjective(
    fact: vizier_rules::ObjectStateFact,
) -> Result<&'static str, RulesTextErrorKind> {
    use vizier_rules::ObjectStateFact;
    Ok(match fact {
        ObjectStateFact::Commander => "commander ",
        ObjectStateFact::OnBattlefield => "permanent ",
        ObjectStateFact::Enchanted => "enchanted ",
        ObjectStateFact::Equipped => "equipped ",
        ObjectStateFact::FaceDown => "face-down ",
        ObjectStateFact::Blocked => "blocked ",
        ObjectStateFact::Unblocked => "unblocked ",
        ObjectStateFact::Suspected => "suspected ",
        ObjectStateFact::Harnessed => "harnessed ",
        ObjectStateFact::Prepared => "prepared ",
        ObjectStateFact::Renowned => "renowned ",
        ObjectStateFact::Monstrous => "monstrous ",
        ObjectStateFact::RingBearer => "Ring-bearer ",
        ObjectStateFact::Saddled => "saddled ",
        ObjectStateFact::Goaded => "goaded ",
        ObjectStateFact::PowerBelowToughness
        | ObjectStateFact::PowerEqualsToughness
        | ObjectStateFact::PowerAboveBase
        | ObjectStateFact::PowerDiffersFromBase
        | ObjectStateFact::LandCouldProduceColorless
        | ObjectStateFact::NoAbilities
        | ObjectStateFact::Nameless
        | ObjectStateFact::Suspended
        | ObjectStateFact::EnteredThisTurn
        | ObjectStateFact::AttackedThisTurn
        | ObjectStateFact::TurnedFaceUpThisTurn
        | ObjectStateFact::WasDealtDamageThisTurn
        | ObjectStateFact::WasDealtNoncombatDamageThisTurn
        | ObjectStateFact::DealtDamageThisTurn
        | ObjectStateFact::HasDealtDamage
        | ObjectStateFact::PutIntoGraveyardThisTurn
        | ObjectStateFact::PutIntoGraveyardFromBattlefieldThisTurn
        | ObjectStateFact::MilledThisTurn
        | ObjectStateFact::DiscardedThisTurn
        | ObjectStateFact::PutIntoGraveyardFromLibraryThisTurn
        | ObjectStateFact::AttackingAlone
        | ObjectStateFact::Kicked
        | ObjectStateFact::KickedTwice
        | ObjectStateFact::Warped
        | ObjectStateFact::Bargained
        | ObjectStateFact::SpectaclePaid
        | ObjectStateFact::TeamworkPaid
        | ObjectStateFact::SurgePaid
        | ObjectStateFact::SneakPaid
        | ObjectStateFact::EmergePaid
        | ObjectStateFact::MadnessPaid
        | ObjectStateFact::ProwlPaid
        | ObjectStateFact::WebSlingingPaid
        | ObjectStateFact::AlternativeCostPaid
        | ObjectStateFact::Foretold
        | ObjectStateFact::KickedWithFirst
        | ObjectStateFact::KickedWithSecond
        | ObjectStateFact::Escaped
        | ObjectStateFact::HasAdventure
        | ObjectStateFact::ControlledSinceTurnBegan
        | ObjectStateFact::OneTarget
        | ObjectStateFact::Damaged => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "static selector state",
            ));
        }
    })
}

/// The subject of an attached source names the enchanted object, or any permanent.
fn append_attached_subject(
    catalog: &DefinitionCatalog,
    output: &mut TokenBuilder,
    selector: &StaticSelectorDefinition,
    capitalized: bool,
    include_types: bool,
) -> Result<(), RulesTextErrorKind> {
    output.text(if capitalized {
        "Enchanted "
    } else {
        "enchanted "
    });
    let all_types = selector.type_match == crate::StaticTypeMatch::Any
        && selector.permanent_types.len() == crate::PermanentType::ALL.len()
        && crate::PermanentType::ALL.iter().all(|kind| {
            catalog
                .registries
                .card_types
                .id_for(kind.oracle_name())
                .is_some_and(|id| selector.permanent_types.contains(&id))
        });
    if all_types && selector.subtypes.is_empty() {
        output.text("permanent");
    } else {
        append_selector_noun_with_types(catalog, output, selector, false, false, include_types)?;
    }
    Ok(())
}

fn render_attack_power_restriction(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    minimum_power: i64,
) -> Vec<RulesTextToken> {
    let mut output = TokenBuilder::default();
    output.extend(object_subject(catalog, face, true));
    output.text(" can't attack if defending player controls an untapped creature with power ");
    output.token(number(minimum_power, NumberStyle::Digits));
    output.text(" or greater.");
    output.finish()
}

pub(super) fn append_selector_noun(
    catalog: &DefinitionCatalog,
    output: &mut TokenBuilder,
    selector: &StaticSelectorDefinition,
    plural: bool,
    capitalized: bool,
) -> Result<(), RulesTextErrorKind> {
    append_selector_noun_with_types(catalog, output, selector, plural, capitalized, false)
}

// The general selection grammar uses subtypes as qualifiers of explicit card
// types. Older tribal forms deliberately use a plural subtype as the noun.
fn append_selector_noun_with_types(
    catalog: &DefinitionCatalog,
    output: &mut TokenBuilder,
    selector: &StaticSelectorDefinition,
    plural: bool,
    capitalized: bool,
    include_types: bool,
) -> Result<(), RulesTextErrorKind> {
    let token = matches!(
        selector.object_relation,
        StaticObjectRelation::Token | StaticObjectRelation::OtherTokenThanSource
    );
    let noun_plural = plural && !token;
    let qualified_types = include_types && !selector.permanent_types.is_empty();
    for (index, subtype) in selector.subtypes.iter().enumerate() {
        if include_types && index > 0 {
            output.text(" or ");
        }
        let token = RulesTextToken::Subtype(*subtype, TermCase::Canonical);
        if noun_plural && !qualified_types {
            super::subtype_plural::append(catalog, output, token)?;
        } else {
            output.token(token);
        }
    }
    if !selector.subtypes.is_empty() {
        if !qualified_types {
            if token {
                output.text(if plural { " tokens" } else { " token" });
            }
            return Ok(());
        }
        output.text(" ");
    }
    if selector.permanent_types.is_empty() {
        output.text(match (token, plural, capitalized && output.is_empty()) {
            (true, true, true) => "Tokens",
            (true, true, false) => "tokens",
            (true, false, true) => "Token",
            (true, false, false) => "token",
            (false, true, _) => "permanents",
            (false, false, _) => "permanent",
        });
        return Ok(());
    }
    let intersection = selector.type_match == crate::StaticTypeMatch::All;
    let count = if include_types || intersection {
        selector.permanent_types.len()
    } else {
        1
    };
    for (index, card_type) in selector.permanent_types.iter().take(count).enumerate() {
        if index > 0 {
            output.text(if intersection { " " } else { " or " });
        }
        output.token(RulesTextToken::CardType(
            *card_type,
            if capitalized && output.is_empty() {
                TermCase::Capitalized
            } else {
                TermCase::Lowercase
            },
        ));
        if noun_plural && (!intersection || index + 1 == count) {
            output.text("s");
        }
    }
    if token {
        output.text(if plural { " tokens" } else { " token" });
    }
    Ok(())
}

fn number(value: i64, style: NumberStyle) -> RulesTextToken {
    RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(value),
        style,
    })
}
