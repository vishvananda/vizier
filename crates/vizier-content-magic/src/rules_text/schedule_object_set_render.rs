//! Render timing, selected objects and per-object guards from typed operands.

use vizier_rules::{DurationKind, QueryKind};

use super::decode::append_duration_words;
use super::fragments::TokenBuilder;
use super::object_set_decode::{Selection, destruction};
use super::schedule_object_set_decode::{decode, plain_ability};
use super::token::{RulesTextErrorKind, RulesTextToken, SemanticTokenKind, TermCase};
use crate::{AbilityDefinition, AbilityKind, DefinitionCatalog, PermanentType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let schedule = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .and_then(|program| decode(ability, program))
        .ok_or_else(invalid)?;
    let (linked, _) =
        super::schedule_payload::linked_companion(catalog, ability, Some(schedule.boundary))
            .ok_or_else(invalid)?;
    if linked.kind != AbilityKind::Triggered
        || !plain_ability(linked)
        || !linked.captures.is_empty()
    {
        return Err(invalid());
    }
    let payload = linked
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .and_then(destruction)
        .ok_or_else(invalid)?;
    let mut output = TokenBuilder::default();
    if let Some(duration) = &schedule.attack_duration {
        output.text("Creatures the active player controls attack ");
        if *duration == DurationKind::UntilEndOfTurn {
            output.text("this turn if able.");
        } else {
            output.text("if able ");
            append_duration_words(&mut output, duration, false)?;
            output.text(".");
        }
        output.text("\n");
    }
    // The active player is captured at registration, not recomputed at the
    // delayed boundary. The schedule's controller scope is independent.
    let needs_player = payload.selection.controlled()
        || payload
            .conditions
            .iter()
            .any(|(kind, _)| control_history(*kind));
    if needs_player && schedule.attack_duration.is_none() {
        output.text("Note the active player. ");
    }
    output.text("At the beginning of ");
    super::schedule_render::append_boundary_subject(&mut output, schedule.boundary, "your");
    output.text(", destroy all ");
    append_selection(&mut output, catalog, &payload.selection)?;
    let mut has_attack_condition = false;
    for (kind, positive) in &payload.conditions {
        if matches!(
            kind,
            QueryKind::ObjectAttackedThisTurn | QueryKind::ObjectInSet
        ) {
            output.text(if has_attack_condition {
                " and "
            } else {
                " that "
            });
            output.text(if *positive {
                "attacked this turn"
            } else {
                "didn't attack this turn"
            });
            has_attack_condition = true;
        }
    }
    output.text(".");
    for (kind, positive) in &payload.conditions {
        if control_history(*kind) {
            output.text(" Ignore this effect for each ");
            output.text(if payload.selection.types == [PermanentType::Creature] {
                "creature"
            } else {
                "permanent"
            });
            output.text(if *positive {
                " the player didn't control continuously"
            } else {
                " the player controlled continuously"
            });
            output.text(" since the beginning of the turn.");
        }
    }
    if !payload.regeneration {
        output.text(" They can't be regenerated.");
    }
    Ok(output.finish())
}

pub(super) fn append_selection(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    selection: &Selection,
) -> Result<(), RulesTextErrorKind> {
    if let Some(tapped) = selection.tapped {
        output.text(if tapped { "tapped " } else { "untapped " });
    }
    if selection.nontoken {
        output.text("nontoken ");
    }
    for (name, included) in &selection.subtypes {
        if !included {
            output.text("non-");
        }
        let id = catalog.registries.subtypes.id_for(name).ok_or(
            RulesTextErrorKind::MissingSemanticToken(SemanticTokenKind::Subtype),
        )?;
        output.token(RulesTextToken::Subtype(id, TermCase::Canonical));
        output.text(" ");
    }
    if let [ty] = selection.types.as_slice() {
        append_type(output, catalog, *ty)?;
    } else {
        output.text("permanents");
    }
    if selection.controlled() {
        output.text(" that player controls");
    }
    if selection.types.len() > 1 {
        output.text(" that are ");
        for (index, ty) in selection.types.iter().enumerate() {
            if index > 0 {
                output.text(if index + 1 == selection.types.len() {
                    " or "
                } else {
                    ", "
                });
            }
            append_type(output, catalog, *ty)?;
        }
    }
    if let Some(expansion) = selection.expansion {
        output.text(" with a name originally printed in the ");
        output.text(
            expansion
                .oracle_name()
                .ok_or(RulesTextErrorKind::MissingSemanticToken(
                    SemanticTokenKind::Expansion,
                ))?,
        );
        output.text(" expansion");
    }
    Ok(())
}

fn append_type(
    output: &mut TokenBuilder,
    catalog: &DefinitionCatalog,
    ty: PermanentType,
) -> Result<(), RulesTextErrorKind> {
    let id = catalog
        .registries
        .card_types
        .id_for(ty.oracle_name())
        .ok_or(RulesTextErrorKind::MissingSemanticToken(
            SemanticTokenKind::CardType,
        ))?;
    output.token(RulesTextToken::CardType(id, TermCase::Lowercase));
    output.text("s");
    Ok(())
}

const fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("complete scheduled object-set contract")
}

fn control_history(kind: QueryKind) -> bool {
    matches!(
        kind,
        QueryKind::ObjectContinuouslyControlledBySinceTurnStart
            | QueryKind::ObjectContinuouslyControlledSinceTimestamp
    )
}
