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
    let selector = selector.ok_or(RulesTextErrorKind::InvalidProgramShape(
        "static contribution selector",
    ))?;
    let mut output = TokenBuilder::default();
    if let Some(counter) = selector.with_counter {
        // Counter-qualified wording below does not yet render token/source
        // qualifiers. Refuse rather than silently omit them.
        if matches!(
            selector.object_relation,
            StaticObjectRelation::Nontoken | StaticObjectRelation::OtherNontokenThanSource
        ) {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "counter-qualified nontoken selector",
            ));
        }
        let mut unqualified = selector.clone();
        unqualified.with_counter = None;
        output.text(if capitalized { "Each " } else { "each " });
        append_selector_noun_with_types(
            catalog,
            &mut output,
            &unqualified,
            false,
            false,
            include_types,
        )?;
        match selector.controller {
            StaticControllerScope::SourceController => output.text(" you control"),
            StaticControllerScope::Any => {}
            _ => {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "counter-qualified controller",
                ));
            }
        }
        output.text(" with a ");
        output.token(RulesTextToken::Counter(counter));
        output.text(" on it");
        return Ok((output.finish(), true));
    }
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
        output.text(if capitalized {
            "Enchanted "
        } else {
            "enchanted "
        });
        let all_types = selector.permanent_types.len() == crate::PermanentType::ALL.len()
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
            append_selector_noun_with_types(
                catalog,
                &mut output,
                selector,
                false,
                false,
                include_types,
            )?;
        }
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
            || selector.with_counter.is_some()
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
        StaticObjectRelation::OtherThanSource | StaticObjectRelation::OtherNontokenThanSource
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
    Ok((output.finish(), false))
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
    let qualified_types = include_types && !selector.permanent_types.is_empty();
    for (index, subtype) in selector.subtypes.iter().enumerate() {
        if include_types && index > 0 {
            output.text(" or ");
        }
        let token = RulesTextToken::Subtype(*subtype, TermCase::Canonical);
        if plural && !qualified_types {
            let singular = token.plain_text(catalog)?;
            let plural = super::subtype_plural::plural(&singular);
            // Preserve semantic tokens for regular plurals and land-type substitutions.
            if let Some(suffix) = plural.strip_prefix(&singular) {
                output.token(token);
                output.text(suffix);
            } else {
                output.text(plural);
            }
        } else {
            output.token(token);
        }
    }
    if !selector.subtypes.is_empty() {
        if !qualified_types {
            return Ok(());
        }
        output.text(" ");
    }
    if selector.permanent_types.is_empty() {
        output.text(if plural { "permanents" } else { "permanent" });
        return Ok(());
    }
    let count = if include_types {
        selector.permanent_types.len()
    } else {
        1
    };
    for (index, card_type) in selector.permanent_types.iter().take(count).enumerate() {
        if index > 0 {
            output.text(" or ");
        }
        output.token(RulesTextToken::CardType(
            *card_type,
            if capitalized && output.is_empty() {
                TermCase::Capitalized
            } else {
                TermCase::Lowercase
            },
        ));
        if plural {
            output.text("s");
        }
    }
    Ok(())
}

fn number(value: i64, style: NumberStyle) -> RulesTextToken {
    RulesTextToken::Number(NumberToken {
        expression: crate::NumberExpr::Constant(value),
        style,
    })
}
