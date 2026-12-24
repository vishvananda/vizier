#[derive(Clone, Copy)]
struct ModifierWording {
    universal_subject: bool,
    subtype_creatures: bool,
    additional_modifier: bool,
    subject: ModifierSubject,
    condition_position: modifier_prefix::ConditionPosition,
    ability_word: Option<ModifierAbilityWord>,
}

#[derive(Clone, Copy)]
enum ModifierSubject {
    Default,
    Typed,
    EachOtherSubtype,
}

#[derive(Clone, Copy)]
enum ModifierAbilityWord {
    Descend,
    Threshold,
    Delirium,
    Metalcraft,
    FatefulHour,
    Hellbent,
    Celebration,
    Jump,
    Infusion,
}

impl ModifierWording {
    fn append_ability_word(
        self,
        output: &mut TokenBuilder,
        condition: Option<&crate::PermanentSetCondition>,
    ) -> Result<(), RulesTextErrorKind> {
        match self.ability_word {
            Some(ModifierAbilityWord::Descend) => {
                output.extend(super::descend_render::ability_word(condition)?);
            }
            Some(ModifierAbilityWord::Threshold) => output.text("Threshold — "),
            Some(ModifierAbilityWord::Delirium) => output.text("Delirium — "),
            Some(ModifierAbilityWord::Metalcraft) => output.text("Metalcraft — "),
            Some(ModifierAbilityWord::Infusion) => output.text("Infusion — "),
            Some(ModifierAbilityWord::Celebration) => output.text("Celebration — "),
            Some(ModifierAbilityWord::FatefulHour) => output.text("Fateful hour — "),
            Some(ModifierAbilityWord::Hellbent) => output.text("Hellbent — "),
            Some(ModifierAbilityWord::Jump) => output.text("Jump — "),
            None => {}
        }
        Ok(())
    }

    fn leading_descend(
        self,
        (power, toughness, keyword): (i64, i64, Option<GrantedKeyword>),
    ) -> bool {
        matches!(self.ability_word, Some(ModifierAbilityWord::Descend))
            && keyword.is_some()
            && (power != 0 || toughness != 0)
    }

    fn from_mechanic(mechanic: Option<&str>) -> Self {
        Self {
            subject: match mechanic {
                Some("continuous.static_power_toughness") => ModifierSubject::Typed,
                Some("continuous.each_other_subtype_creature_modifier") => {
                    ModifierSubject::EachOtherSubtype
                }
                _ => ModifierSubject::Default,
            },
            universal_subject: matches!(
                mechanic,
                Some(
                    "continuous.static_power_toughness_all_creatures"
                        | "continuous.static_power_toughness_all_subtype_creatures"
                        | "continuous.static_power_toughness_all_color"
                        | "continuous.static_power_toughness_all_subtype"
                        | "continuous.conditional_static_modifier_all_color"
                        | "continuous.conditional_static_modifier_leading_all_color"
                        | "continuous.threshold_static_modifier_leading_all_color"
                )
            ),
            subtype_creatures: mechanic.is_some_and(|mechanic| {
                matches!(
                    mechanic,
                    "continuous.static_power_toughness_keyword_subtype_creatures"
                        | "continuous.static_power_toughness_other_subtype_creatures"
                )
            }),
            additional_modifier: mechanic == Some("continuous.conditional_static_modifier_also"),
            condition_position: modifier_prefix::condition_position(mechanic),
            ability_word: match mechanic {
                Some("continuous.descend_static_modifier") => Some(ModifierAbilityWord::Descend),
                Some(
                    "continuous.threshold_static_modifier"
                    | "continuous.threshold_static_modifier_leading"
                    | "continuous.threshold_static_modifier_leading_all_color",
                ) => Some(ModifierAbilityWord::Threshold),
                Some("infusion.static") => Some(ModifierAbilityWord::Infusion),
                Some("continuous.celebration") => Some(ModifierAbilityWord::Celebration),
                Some("continuous.fateful_hour") => Some(ModifierAbilityWord::FatefulHour),
                Some("continuous.hellbent") => Some(ModifierAbilityWord::Hellbent),
                Some("continuous.turn_scoped_source_keyword_labelled") => {
                    Some(ModifierAbilityWord::Jump)
                }
                Some("continuous.delirium") => Some(ModifierAbilityWord::Delirium),
                Some("continuous.metalcraft" | "continuous.metalcraft_trailing") => {
                    Some(ModifierAbilityWord::Metalcraft)
                }
                _ => None,
            },
        }
    }
}

fn render_modifier(
    renderer: &super::render::RulesTextRenderer<'_>,
    catalog: &DefinitionCatalog,
    source: (AbilitySource<'_>, &AbilityDefinition),
    selector: Option<&StaticSelectorDefinition>,
    modifier: (i64, i64, Option<GrantedKeyword>),
    condition: Option<&crate::PermanentSetCondition>,
    wording: ModifierWording,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let (face, ability) = source;
    let (power, toughness, keyword) = modifier;
    // A keyword-only contribution's creature restriction is semantic: unlike
    // a stat modifier, it also distinguishes noncreature Kindred permanents.
    let wording = ModifierWording {
        subtype_creatures: wording.subtype_creatures
            || (power == 0
                && toughness == 0
                && keyword.is_some()
                && selector.is_some_and(|selector| {
                    selector.object_relation == StaticObjectRelation::OtherThanSource
                        && selector.subtypes.len() == 1
                        && catalog
                            .registries
                            .card_types
                            .id_for("Creature")
                            .is_some_and(|creature| selector.permanent_types == [creature])
                })),
        ..wording
    };
    let leading_descend = wording.leading_descend(modifier);
    // A turn scope reads as a leading adverbial; the permanent set it may also
    // carry still reads as the trailing "as long as" clause.
    let turn_scope = condition.and_then(|condition| condition.predicate.source_controller_turn);
    // A scope-only condition names no permanent set, so it has no trailing
    // "as long as" clause. Every other condition keeps the one it had.
    let max_speed = condition.is_some_and(super::max_speed_render::is_max_speed);
    let set_condition = condition.filter(|_| !max_speed).filter(|condition| {
        condition.predicate.source_controller_turn.is_none()
            || condition.predicate.constrains_permanents()
    });
    let leading_condition = set_condition.filter(|condition| {
        leading_descend
            || matches!(
                wording.condition_position,
                modifier_prefix::ConditionPosition::Leading
            )
            || condition.predicate.attached_basic_land_type.is_some()
            || matches!(
                condition.quantifier,
                crate::PermanentSetQuantifier::AttachedObjectHasCardType(_)
            )
            || matches!(
                condition.quantifier,
                crate::PermanentSetQuantifier::SourceCounterCountExact { .. }
                    | crate::PermanentSetQuantifier::SourceCounterCountAtLeast { .. }
            )
    });
    let source_counter_leading = leading_condition.is_some_and(is_source_counter_condition);
    let trailing_condition = set_condition.filter(|condition| {
        !leading_descend
            && !matches!(
                wording.condition_position,
                modifier_prefix::ConditionPosition::Leading
            )
            && condition.predicate.attached_basic_land_type.is_none()
            && !matches!(
                condition.quantifier,
                crate::PermanentSetQuantifier::AttachedObjectHasCardType(_)
            )
            && !matches!(
                condition.quantifier,
                crate::PermanentSetQuantifier::SourceCounterCountExact { .. }
                    | crate::PermanentSetQuantifier::SourceCounterCountAtLeast { .. }
            )
    });
    let (mut subject, singular) = modifier_subject(
        catalog,
        selector,
        wording,
        source_counter_leading,
        leading_condition,
        turn_scope,
    )?;

    if selector.is_some_and(|selector| selector.object_relation == StaticObjectRelation::Source)
        && ability.traits.iter().any(|value| {
            matches!(
                value,
                crate::AbilityTrait::CardNameSelfReference
                    | crate::AbilityTrait::ShortCardNameSelfReference
            )
        })
    {
        subject = super::fragments::source_subject(catalog, face, ability, turn_scope.is_none());
    }

    let mut output = TokenBuilder::default();
    if let Some(tapped) = selector.and_then(|selector| selector.source_tapped) {
        if condition.is_some() || turn_scope.is_some() {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source tap condition combined with another modifier condition",
            ));
        }
        output.text("As long as ");
        output.extend(object_subject(catalog, face, false));
        output.text(if tapped {
            " is tapped, "
        } else {
            " is untapped, "
        });
    }
    if max_speed {
        output.text("Max speed — ");
    }
    wording.append_ability_word(&mut output, condition)?;
    match turn_scope {
        Some(crate::SourceControllerTurnScope::ActivePlayer) => output.text("During your turn, "),
        Some(crate::SourceControllerTurnScope::NonActivePlayer) => {
            output.text("During turns other than yours, ");
        }
        None => {}
    }
    if let Some(condition) = leading_condition {
        output.text("As long as ");
        output.extend(super::permanent_condition_render::render_for_source(
            catalog, face, condition,
        )?);
        output.text(", ");
    }
    if wording.universal_subject {
        output.text(if leading_condition.is_some() {
            "all "
        } else {
            "All "
        });
    }
    output.extend(subject);
    if power == 0 && toughness == 0 && keyword.is_some() {
        output.text(if singular { " has " } else { " have " });
    } else {
        output.text(match (wording.additional_modifier, singular) {
            (true, true) => " also gets ",
            (true, false) => " also get ",
            (false, true) => " gets ",
            (false, false) => " get ",
        });
        append_power_toughness_modifier(
            &mut output,
            crate::NumberExpr::Constant(power),
            crate::NumberExpr::Constant(toughness),
        );
        if keyword.is_some() {
            output.text(if singular { " and has " } else { " and have " });
        }
    }
    if let Some(keyword) = keyword {
        let id = catalog
            .registries
            .keywords
            .id_for(keyword.oracle_name())
            .ok_or(RulesTextErrorKind::MissingSemanticToken(
                super::SemanticTokenKind::Keyword,
            ))?;
        output.token(RulesTextToken::Keyword(id, TermCase::Lowercase));
    }
    let specific_condition = selector.and_then(|value| {
        if value.object_relation == StaticObjectRelation::Source && value.tapped == Some(false) {
            Some(" as long as it's untapped")
        } else if value.blocking {
            Some(" as long as it's blocking")
        } else {
            None
        }
    });
    if let Some(specific_condition) = specific_condition {
        output.text(specific_condition);
        if let Some(condition) = trailing_condition {
            output.text(" and ");
            output.extend(super::permanent_condition_render::render(
                catalog, condition,
            )?);
        }
        output.text(".");
    } else if let Some(condition) = trailing_condition {
        output.text(" as long as ");
        output.extend(super::permanent_condition_render::render(
            catalog, condition,
        )?);
        output.text(".");
    } else {
        output.text(".");
    }
    append_modifier_reminders(
        renderer.reminder_policy(),
        keyword,
        wording,
        selector,
        &mut output,
    );
    Ok(output.finish())
}

fn append_modifier_reminders(
    reminder_policy: super::ReminderPolicy,
    keyword: Option<GrantedKeyword>,
    wording: ModifierWording,
    selector: Option<&StaticSelectorDefinition>,
    output: &mut TokenBuilder,
) {
    if keyword == Some(GrantedKeyword::Banding)
        && reminder_policy == super::ReminderPolicy::Standard
    {
        output.text(" (");
        output.text(super::vocabulary::BANDING_REMINDER);
        output.text(")");
    }
    if keyword == Some(GrantedKeyword::Shroud)
        && (wording.universal_subject
            || selector.is_some_and(|selector| {
                selector.object_relation == StaticObjectRelation::OtherThanSource
                    && selector.subtypes.len() == 1
            }))
        && reminder_policy == super::ReminderPolicy::Standard
    {
        output.text(" (They can't be the targets of spells or abilities.)");
    }
    if (wording.subtype_creatures
        || selector.is_some_and(|selector| {
            selector.object_relation == StaticObjectRelation::OtherThanSource
                && selector.controller == StaticControllerScope::SourceController
                && selector.subtypes.len() == 1
        }))
        && reminder_policy == super::ReminderPolicy::Standard
    {
        let reminder = match keyword {
            Some(GrantedKeyword::Islandwalk) => {
                Some("They can't be blocked as long as defending player controls an Island.")
            }
            Some(GrantedKeyword::Hexproof) => {
                Some("They can't be the targets of spells or abilities your opponents control.")
            }
            Some(GrantedKeyword::Forestwalk) => {
                Some("They can't be blocked as long as defending player controls a Forest.")
            }
            Some(GrantedKeyword::FirstStrike) => {
                Some("They deal combat damage before creatures without first strike.")
            }
            _ => None,
        };
        if let Some(reminder) = reminder {
            output.text(" (");
            output.text(reminder);
            output.text(")");
        }
    }
}

fn is_source_counter_condition(condition: &crate::PermanentSetCondition) -> bool {
    matches!(
        condition.quantifier,
        crate::PermanentSetQuantifier::SourceCounterCountExact { .. }
            | crate::PermanentSetQuantifier::SourceCounterCountAtLeast { .. }
    )
}

fn modifier_subject(
    catalog: &DefinitionCatalog,
    selector: Option<&StaticSelectorDefinition>,
    wording: ModifierWording,
    source_counter_leading: bool,
    leading_condition: Option<&crate::PermanentSetCondition>,
    turn_scope: Option<crate::SourceControllerTurnScope>,
) -> Result<(Vec<RulesTextToken>, bool), RulesTextErrorKind> {
    let creature_type = catalog
        .registries
        .card_types
        .id_for(PermanentType::Creature.oracle_name());
    let source_counter_subject = source_counter_leading
        && selector
            .is_some_and(|selector| selector.object_relation == StaticObjectRelation::Source);
    let attached_type_subject = leading_condition.is_some_and(|condition| {
        matches!(
            condition.quantifier,
            crate::PermanentSetQuantifier::AttachedObjectHasCardType(_)
        )
    }) && selector
        .is_some_and(|selector| selector.object_relation == StaticObjectRelation::AttachedToSource);
    let subject = if source_counter_subject || attached_type_subject {
        (vec![RulesTextToken::Text("it".to_owned())], true)
    } else if leading_condition.is_some() {
        match attached_basic_land_condition_subject(catalog, selector) {
            Some(subject) => (subject, false),
            None => static_subject(catalog, selector, false)?,
        }
    } else if matches!(wording.subject, ModifierSubject::EachOtherSubtype) {
        let selector = selector.ok_or(RulesTextErrorKind::InvalidProgramShape(
            "each other subtype selector",
        ))?;
        if selector.controller != StaticControllerScope::SourceController
            || selector.object_relation != StaticObjectRelation::OtherThanSource
            || selector.subtypes.len() < 2
            || selector
                .subtypes
                .iter()
                .enumerate()
                .any(|(index, subtype)| selector.subtypes[..index].contains(subtype))
            || !selector.excluded_permanent_types.is_empty()
            || selector.supertype.is_some()
            || selector.color.is_some()
            || selector.color_negated
            || selector.tapped.is_some()
            || selector.source_tapped.is_some()
            || selector.object_filter.is_some()
            || selector.predicate.is_some()
            || selector.attacking
            || selector.blocking
            || creature_type.is_none_or(|creature| selector.permanent_types != [creature])
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "each other subtype selector",
            ));
        }
        let mut subject = TokenBuilder::default();
        subject.text("Each other creature you control that's a ");
        for (index, subtype) in selector.subtypes.iter().enumerate() {
            if index > 0 {
                subject.text(if index + 1 == selector.subtypes.len() {
                    if selector.subtypes.len() == 2 {
                        " or "
                    } else {
                        ", or "
                    }
                } else {
                    ", "
                });
            }
            subject.token(RulesTextToken::Subtype(*subtype, TermCase::Canonical));
        }
        (subject.finish(), true)
    } else if matches!(wording.subject, ModifierSubject::Typed) {
        static_subject_with_types(
            catalog,
            selector,
            !wording.universal_subject
                && leading_condition.is_none()
                && turn_scope.is_none()
                && selector.is_none_or(|selector| selector.source_tapped.is_none()),
            true,
        )?
    } else if let Some(subject) =
        modifier_subtype::other_subtype_subject(catalog, selector, wording.subtype_creatures)
    {
        (subject, false)
    } else if let Some(selector) = selector
        && matches!(
            selector.controller,
            StaticControllerScope::Any | StaticControllerScope::SourceController
        )
        && selector.object_relation == StaticObjectRelation::Any
        && creature_type.is_some_and(|creature| selector.permanent_types == [creature])
        && selector.excluded_permanent_types.is_empty()
        && selector.subtypes.len() == 1
        && selector.color.is_none()
        && selector.tapped.is_none()
        && selector.source_tapped.is_none()
        && !selector.attacking
        && !selector.blocking
    {
        let mut subject = TokenBuilder::default();
        subject.token(RulesTextToken::Subtype(
            selector.subtypes[0],
            TermCase::Canonical,
        ));
        subject.text(" creatures");
        if selector.controller == StaticControllerScope::SourceController {
            subject.text(" you control");
        }
        (subject.finish(), false)
    } else {
        static_subject(
            catalog,
            selector,
            !wording.universal_subject && leading_condition.is_none() && turn_scope.is_none(),
        )?
    };
    Ok(subject)
}

fn render_source_counter_modifier(
    catalog: &DefinitionCatalog,
    contribution: Option<&StaticContribution>,
    operation: &StaticOperation,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let StaticOperation::ModifyPowerToughnessBySourceCounters {
        counter,
        power,
        toughness,
    } = operation
    else {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "source-counter power and toughness contribution",
        ));
    };
    let selector = contribution.map(|value| &value.selector);
    let mut output = TokenBuilder::default();
    if selector.is_some_and(|selector| {
        selector.controller == StaticControllerScope::Any
            && selector.object_relation == StaticObjectRelation::Any
    }) {
        output.text("All ");
    }
    let (subject, singular) = static_subject(catalog, selector, output.is_empty())?;
    output.extend(subject);
    output.text(if singular { " gets " } else { " get " });
    append_power_toughness_modifier(
        &mut output,
        crate::NumberExpr::Constant(*power),
        crate::NumberExpr::Constant(*toughness),
    );
    output.text(" for each ");
    output.token(RulesTextToken::Counter(*counter));
    output.text(
        if selector.is_some_and(|selector| {
            selector.object_relation == StaticObjectRelation::AttachedToSource
        }) {
            " on this Aura."
        } else {
            " on this artifact."
        },
    );
    Ok(output.finish())
}
