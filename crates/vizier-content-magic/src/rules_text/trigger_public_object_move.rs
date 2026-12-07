use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog, ManaColor,
    TriggerControllerScope as Scope, TriggerDefinition, TriggerEventKind as Event, TriggerStep,
    TriggerSubject, public_object_selection,
};
use public_object_selection::{
    ChoiceActor, Destination, Filter, SelectedEffect, Selection, TargetedPrefix,
};

use super::fragments::{self, TokenBuilder};
use super::token::{NumberStyle, RulesTextErrorKind, RulesTextToken, TermCase};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Subject {
    Implicit,
    SentenceStart,
    ThatPlayer,
    DefendingPlayer,
}

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("public object selection and consumer")
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let actor = public_object_selection::observed_actor(catalog, ability);
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let (selection, effect) = public_object_selection::decode(program).ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    let subject = match actor {
        Some(ChoiceActor::ActivePlayer) => {
            output.text("At the beginning of each player's upkeep, ");
            Subject::ThatPlayer
        }
        Some(ChoiceActor::SpellCaster) => {
            output.text("Whenever a player casts a spell, ");
            Subject::ThatPlayer
        }
        Some(ChoiceActor::BattlefieldEntryActor) => {
            output.text("Whenever a player puts a nontoken creature onto the battlefield, ");
            Subject::ThatPlayer
        }
        Some(ChoiceActor::DefendingPlayer) => {
            event_prefix(&mut output, catalog, face, ability, trigger).ok_or_else(invalid)?;
            Subject::DefendingPlayer
        }
        None | Some(ChoiceActor::Controller) => {
            if !trigger.additional_events.is_empty()
                || trigger.condition_program.is_some()
                || trigger.intervening_condition.is_some()
                || trigger.observation_condition.is_some()
                || trigger.object_filter.is_some()
                || trigger.exclude_source
                || !trigger.captures.is_empty()
                || !ability.targets.is_empty()
                || ability.resolution_object_choice.is_some()
                || ability.resolution_payment.is_some()
                || ability.resolution_sacrifice.is_some()
            {
                return Err(invalid());
            }
            event_prefix(&mut output, catalog, face, ability, trigger).ok_or_else(invalid)?;
            Subject::Implicit
        }
    };
    selection_body(
        &mut output,
        catalog,
        face,
        ability,
        &selection,
        effect,
        subject,
    )?;
    Ok(output.finish())
}

pub(super) fn render_after_targeted_effect(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    if ability.kind != AbilityKind::Spell || target.minimum != 1 || target.maximum != 1 {
        return Err(invalid());
    }
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let prefixed = public_object_selection::decode_prefixed(program).ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    output.text(match prefixed.prefix {
        TargetedPrefix::Counter => "Counter target ",
        TargetedPrefix::ReturnToOwnerHand => "Return target ",
    });
    output.extend(fragments::target_phrase(catalog, target)?);
    output.text(match prefixed.prefix {
        TargetedPrefix::Counter => ". ",
        TargetedPrefix::ReturnToOwnerHand => " to its owner's hand. ",
    });
    selection_body(
        &mut output,
        catalog,
        face,
        ability,
        &prefixed.selection,
        prefixed.effect,
        Subject::SentenceStart,
    )?;
    Ok(output.finish())
}

pub(super) fn render_activated(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = super::misc_render::resolution_program(catalog, ability)?;
    if ability.kind != AbilityKind::Activated
        || !ability.targets.is_empty()
        || program.kind != vizier_rules::ProgramKind::Resolution
    {
        return Err(invalid());
    }
    let (selection, effect) = public_object_selection::decode(program).ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    output.extend(fragments::ability_activation_prefix(
        catalog, face, ability,
    )?);
    selection_body(
        &mut output,
        catalog,
        face,
        ability,
        &selection,
        effect,
        Subject::SentenceStart,
    )?;
    if let Some(activation) = &ability.activation {
        output.extend(fragments::activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

fn selection_body(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    selection: &Selection,
    effect: SelectedEffect,
    subject: Subject,
) -> Result<(), RulesTextErrorKind> {
    let explicit = match subject {
        Subject::Implicit | Subject::SentenceStart => false,
        Subject::ThatPlayer => {
            output.text("that player ");
            true
        }
        Subject::DefendingPlayer => {
            output.text("the defending player ");
            true
        }
    };
    let optional_single_move = selection.count == 1 && matches!(effect, SelectedEffect::Move(_));
    let may = !selection.required && optional_single_move;
    if may {
        output.text(match subject {
            Subject::SentenceStart => "You may ",
            Subject::Implicit => "you may ",
            Subject::ThatPlayer | Subject::DefendingPlayer => "may ",
        });
    }
    let (lower, upper, singular) = match effect {
        SelectedEffect::Move(Destination::OwnersHand) => ("return ", "Return ", "returns "),
        SelectedEffect::Move(Destination::Exile) => ("exile ", "Exile ", "exiles "),
        SelectedEffect::SetTapped(true) => ("tap ", "Tap ", "taps "),
        SelectedEffect::SetTapped(false) => ("untap ", "Untap ", "untaps "),
        SelectedEffect::Move(Destination::OwnersGraveyard | Destination::Battlefield { .. }) => {
            return Err(invalid());
        }
    };
    output.text(if may {
        lower
    } else if explicit {
        singular
    } else if subject == Subject::SentenceStart {
        upper
    } else {
        lower
    });
    if !selection.required && !optional_single_move {
        output.text("up to ");
    }
    selection_phrase(output, catalog, selection, explicit)?;
    if selection.filters.contains(&Filter::OtherThanSource) {
        output.text(" other than ");
        output.extend(fragments::source_subject(catalog, face, ability, false));
    }
    if effect == SelectedEffect::Move(Destination::OwnersHand) {
        output.text(if selection.count == 1 {
            " to its owner's hand"
        } else {
            " to their owners' hands"
        });
    }
    output.text(".");
    Ok(())
}

fn event_prefix(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    trigger: &TriggerDefinition,
) -> Option<()> {
    use AbilityZone::{Battlefield, Graveyard};
    let when = match (
        trigger.event,
        trigger.subject,
        trigger.controller_scope,
        trigger.step,
        trigger.from_zone,
        trigger.to_zone,
    ) {
        (
            Event::StepOrPhase,
            TriggerSubject::Any,
            Scope::SourceController,
            Some(TriggerStep::Upkeep),
            None,
            None,
        ) => {
            output.text("At the beginning of your upkeep, ");
            return Some(());
        }
        (Event::ZoneChange, TriggerSubject::Source, Scope::Any, None, None, Some(Battlefield)) => {
            " enters, "
        }
        (
            Event::ZoneChange,
            TriggerSubject::Source,
            Scope::Any,
            None,
            Some(Battlefield),
            Some(Graveyard),
        ) => " dies, ",
        (Event::ZoneChange, TriggerSubject::Source, Scope::Any, None, Some(Battlefield), None) => {
            " leaves the battlefield, "
        }
        (Event::AttackersDeclared, TriggerSubject::Source, Scope::Any, None, None, None) => {
            " attacks, "
        }
        _ => return None,
    };
    output.text(if trigger.event == Event::AttackersDeclared {
        "Whenever "
    } else {
        "When "
    });
    output.extend(fragments::source_subject(catalog, face, ability, false));
    output.text(when);
    Some(())
}

fn selection_phrase(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    selection: &Selection,
    explicit_subject: bool,
) -> Result<(), RulesTextErrorKind> {
    output.token(fragments::number(
        i64::from(selection.count),
        NumberStyle::Word,
    ));
    output.text(" ");
    if selection.filters.contains(&Filter::Nontoken) {
        output.text("nontoken ");
    }
    for &filter in &selection.filters {
        match filter {
            Filter::Color(colors) => {
                if colors.bits() == 0 {
                    output.token(RulesTextToken::Color(
                        ManaColor::Colorless,
                        TermCase::Lowercase,
                    ));
                } else {
                    let colors: Vec<_> = ManaColor::ALL
                        .into_iter()
                        .filter(|color| colors.contains(*color))
                        .collect();
                    fragments::append_colors(output, &colors);
                }
                output.text(" ");
            }
            Filter::NonCardType(kind) => {
                let id = catalog
                    .registries
                    .card_types
                    .id_for(kind.oracle_name())
                    .ok_or_else(invalid)?;
                output.text("non");
                output.token(RulesTextToken::CardType(id, TermCase::Lowercase));
                output.text(" ");
            }
            Filter::Tapped(true) => output.text("tapped "),
            Filter::Tapped(false) => output.text("untapped "),
            Filter::CardType(_)
            | Filter::Nontoken
            | Filter::ControlledByChooser
            | Filter::OtherThanSource => {}
        }
    }
    let mut types = selection
        .filters
        .iter()
        .filter_map(|filter| match filter {
            Filter::CardType(kind) => Some(*kind),
            _ => None,
        })
        .peekable();
    if types.peek().is_none() {
        output.text("permanent");
    }
    while let Some(kind) = types.next() {
        let id = catalog
            .registries
            .card_types
            .id_for(kind.oracle_name())
            .ok_or_else(invalid)?;
        output.token(RulesTextToken::CardType(id, TermCase::Lowercase));
        if types.peek().is_some() {
            output.text(" ");
        }
    }
    if selection.count != 1 {
        output.text("s");
    }
    if selection.filters.contains(&Filter::ControlledByChooser) {
        output.text(if explicit_subject {
            " they control"
        } else {
            " you control"
        });
    }
    Ok(())
}
