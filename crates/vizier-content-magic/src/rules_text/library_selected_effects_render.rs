//! Render a bound library selection and the typed effects that consume it.
use super::fragments::{
    TokenBuilder, ability_activation_prefix, activation_suffix, indefinite_article_for_text,
};
use super::token::{NumberStyle, RulesTextErrorKind, RulesTextToken, TermCase};
use crate::bound_library_move::{self, Destination};
use crate::bound_library_search::SearchPlayers;
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityTrait, AbilityZone, CardTypeId,
    DefinitionCatalog, TargetPredicate, TriggerPlayer,
};
use vizier_rules::{
    ActionKind, Operation, ProgramKind, ProposalKind, Register, SelectorKind, ValueType,
};

#[path = "library_search_instruction_render.rs"]
mod instruction;
pub(super) use instruction::render_mode;

fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("selected library effects")
}

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let Some(choice) = ability.resolution_object_choice.as_deref() else {
        return instruction::render(catalog, face, ability, program);
    };
    if choice.source_player != TriggerPlayer::AbilityController
        || choice.chooser != TriggerPlayer::AbilityController
        || choice.minimum != 0
        || choice.maximum == 0
        || choice.reveal
        || !ability.targets.is_empty()
    {
        return Err(invalid());
    }
    let [owner, objects] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    if owner.value_type != ValueType::Player || objects.value_type != ValueType::ObjectSet {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    let optional = ability.traits.contains(&AbilityTrait::OptionalResolution);
    let effects = match (ability.kind, optional, program.operations.as_slice()) {
        (
            AbilityKind::Spell,
            false,
            [
                Operation::Capture { value, .. },
                effects @ ..,
                Operation::Return,
            ],
        ) if program.kind == ProgramKind::TriggerResolution && owner == value => {
            // The Saga renderer adds the chapter symbols around this body.
            output.text("Search your library for");
            effects
        }
        (AbilityKind::Spell, false, [effects @ .., Operation::Return]) => {
            output.text("Search your library for");
            effects
        }
        (AbilityKind::Activated, false, [effects @ .., Operation::Return]) => {
            output.extend(ability_activation_prefix(catalog, face, ability)?);
            output.text("Search your library for");
            effects
        }
        (
            AbilityKind::Triggered,
            optional,
            [
                Operation::Capture { value, .. },
                effects @ ..,
                Operation::Return,
            ],
        ) if owner == value => {
            let trigger = ability
                .trigger
                .as_deref()
                .filter(|trigger| crate::card_shape::is_source_entry_trigger(trigger))
                .ok_or_else(invalid)?;
            super::trigger_render::append_simple_trigger_prefix(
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
            effects
        }
        _ => return Err(invalid()),
    };
    render_filter(&mut output, catalog, &choice.predicate, choice.maximum)?;
    render_steps(
        &mut output,
        SearchPlayers {
            controller: *owner,
            target: None,
            chooser: *owner,
            owner: *owner,
        },
        *objects,
        effects,
        choice.maximum,
    )?;
    output.text(".");
    if let Some(activation) = &ability.activation {
        output.extend(activation_suffix(catalog, face, activation));
    }
    Ok(output.finish())
}

fn render_filter(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    predicate: &TargetPredicate,
    maximum: u16,
) -> Result<(), RulesTextErrorKind> {
    match predicate {
        TargetPredicate::ZoneCards {
            zone: AbilityZone::Library,
            card_types,
            required_supertypes,
            required_subtypes,
        } if required_supertypes.is_empty() && required_subtypes.is_empty() => {
            render_card_types(output, catalog, card_types, maximum)?;
        }
        TargetPredicate::ZoneCards {
            zone: AbilityZone::Library,
            card_types,
            required_supertypes,
            required_subtypes,
        } if required_subtypes.is_empty()
            && let ([kind], [qualifier]) =
                (card_types.as_slice(), required_supertypes.as_slice()) =>
        {
            let qualifier = catalog
                .registries
                .supertypes
                .get(*qualifier)
                .ok_or_else(invalid)?
                .external_id
                .to_lowercase();
            let kind = catalog
                .registries
                .card_types
                .get(*kind)
                .ok_or_else(invalid)?
                .external_id
                .to_lowercase();
            quantity(output, &qualifier, maximum);
            output.text(format!(" {qualifier} {kind}"));
        }
        TargetPredicate::ZoneCards {
            zone: AbilityZone::Library,
            card_types,
            required_supertypes,
            required_subtypes,
        } if card_types.is_empty()
            && required_supertypes.len() <= 1
            && let [subtype] = required_subtypes.as_slice() =>
        {
            if let [qualifier] = required_supertypes.as_slice() {
                let name = catalog
                    .registries
                    .supertypes
                    .get(*qualifier)
                    .ok_or_else(invalid)?
                    .external_id
                    .to_lowercase();
                quantity(output, &name, maximum);
                output.text(format!(" {name}"));
            } else {
                let name = &catalog
                    .registries
                    .subtypes
                    .get(*subtype)
                    .ok_or_else(invalid)?
                    .external_id;
                quantity(output, name, maximum);
            }
            output.text(" ");
            output.token(RulesTextToken::Subtype(*subtype, TermCase::Canonical));
        }
        TargetPredicate::SourceControllerZoneCardsWithAnySubtype {
            zone: AbilityZone::Library,
            subtypes,
        } => {
            let first = subtypes.first().ok_or_else(invalid)?;
            let name = &catalog
                .registries
                .subtypes
                .get(*first)
                .ok_or_else(invalid)?
                .external_id;
            quantity(output, name, maximum);
            output.text(" ");
            for (index, subtype) in subtypes.iter().enumerate() {
                if index != 0 {
                    output.text(if index + 1 == subtypes.len() {
                        if index == 1 { " or " } else { ", or " }
                    } else {
                        ", "
                    });
                }
                output.token(RulesTextToken::Subtype(*subtype, TermCase::Canonical));
            }
        }
        TargetPredicate::SourceControllerZoneCards {
            zone: AbilityZone::Library,
            card_types,
        } => {
            render_card_types(output, catalog, card_types, maximum)?;
        }
        _ => return Err(invalid()),
    }
    output.text(if maximum == 1 { " card" } else { " cards" });
    Ok(())
}

fn render_card_types(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    card_types: &[CardTypeId],
    maximum: u16,
) -> Result<(), RulesTextErrorKind> {
    let names = card_types
        .iter()
        .map(|kind| {
            let definition = catalog
                .registries
                .card_types
                .get(*kind)
                .ok_or_else(invalid)?;
            Ok(definition.external_id.to_lowercase())
        })
        .collect::<Result<Vec<_>, RulesTextErrorKind>>()?;
    let [first, ..] = names.as_slice() else {
        return Err(invalid());
    };
    quantity(output, first, maximum);
    output.text(format!(" {}", names.join(" or ")));
    Ok(())
}

fn quantity(output: &mut TokenBuilder, first: &str, maximum: u16) {
    match maximum {
        1 => output.text(format!(
            " {}",
            indefinite_article_for_text(first).trim_end()
        )),
        vizier_rules::MAXIMUM_BOUNDED_ITEMS => output.text(" any number of"),
        count => {
            output.text(" up to ");
            output.token(super::fragments::number(
                i64::from(count),
                NumberStyle::Word,
            ));
        }
    }
}

fn render_steps(
    output: &mut TokenBuilder,
    players: SearchPlayers,
    objects: Register,
    mut effects: &[Operation],
    maximum: u16,
) -> Result<(), RulesTextErrorKind> {
    let mut viewers = None;
    let mut shuffled = false;
    while !effects.is_empty() {
        effects = match effects {
            [
                Operation::Select {
                    out,
                    selector: SelectorKind::PlayersInTurnOrder,
                    inputs,
                    ..
                },
                rest @ ..,
            ] if inputs.is_empty() => {
                viewers = Some(*out);
                rest
            }
            [
                Operation::ProposeEvent {
                    kind: ProposalKind::Reveal,
                    inputs,
                },
                rest @ ..,
            ] if viewers.is_some_and(|all| inputs.as_slice() == [objects, all]) => {
                output.text(if maximum == 1 {
                    ", reveal it"
                } else {
                    ", reveal them"
                });
                shuffled = false;
                rest
            }
            [movement @ Operation::Simultaneous { .. }, rest @ ..] => {
                let (destination, controlled_by_you) =
                    bound_library_move::decode(movement, players.controller, objects, maximum)
                        .map(|destination| (destination, true))
                        .or_else(|| {
                            bound_library_move::decode(movement, players.target?, objects, maximum)
                                .map(|destination| (destination, false))
                        })
                        .ok_or_else(invalid)?;
                if destination == Destination::Exile {
                    output.text(if maximum == 1 {
                        ", exile it"
                    } else {
                        ", exile them"
                    });
                } else {
                    output.text(if maximum == 1 {
                        ", put it"
                    } else {
                        ", put them"
                    });
                    match destination {
                        Destination::OwnersHand => {
                            output.text(if players.owner == players.controller {
                                " into your hand"
                            } else if maximum == 1 {
                                " into its owner's hand"
                            } else {
                                " into their owners' hands"
                            });
                        }
                        Destination::OwnersGraveyard => {
                            output.text(if players.owner == players.controller {
                                " into your graveyard"
                            } else if maximum == 1 {
                                " into its owner's graveyard"
                            } else {
                                " into their owners' graveyards"
                            });
                        }
                        Destination::Exile => {}
                        Destination::Battlefield { tapped: false } => {
                            output.text(" onto the battlefield");
                        }
                        Destination::Battlefield { tapped: true } => {
                            output.text(" onto the battlefield tapped");
                        }
                    }
                    if players.target.is_some()
                        && matches!(destination, Destination::Battlefield { .. })
                    {
                        output.text(if controlled_by_you {
                            " under your control"
                        } else {
                            " under that player's control"
                        });
                    }
                }
                shuffled = false;
                rest
            }
            [
                Operation::ApplyAction {
                    kind: ActionKind::ShuffleLibrary,
                    inputs,
                    continuation_slot: None,
                    item_bound,
                },
                rest @ ..,
            ] if *item_bound == maximum
                && (inputs.len() == 1
                    || matches!(inputs.as_slice(), [_, selected] if *selected == objects))
                && inputs.first().is_some_and(|player| {
                    *player == players.controller || Some(*player) == players.target
                }) =>
            {
                output.text(if inputs.first() == Some(&players.controller) {
                    ", then shuffle"
                } else {
                    ", then that player shuffles"
                });
                shuffled = true;
                rest
            }
            [
                Operation::ConstBool { out, value: bottom },
                Operation::ApplyAction {
                    kind: ActionKind::ReorderLibraryObjects,
                    inputs,
                    continuation_slot: None,
                    item_bound,
                },
                rest @ ..,
            ] if *item_bound == maximum && inputs.as_slice() == [players.owner, objects, *out] => {
                let prefix = if shuffled { " and" } else { ", then" };
                let edge = if *bottom { "the bottom" } else { "top" };
                if maximum == 1 {
                    output.text(format!("{prefix} put that card on {edge}"));
                } else {
                    output.text(format!(
                        "{prefix} put them on {edge} of your library in any order"
                    ));
                }
                shuffled = false;
                rest
            }
            _ => return Err(invalid()),
        };
    }
    Ok(())
}
