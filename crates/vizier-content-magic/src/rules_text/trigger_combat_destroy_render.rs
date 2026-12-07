use vizier_rules::ActionKind;

use crate::{
    AbilityDefinition, AbilityTrait, DefinitionCatalog, TargetPredicate, TriggerEventKind,
};

use super::super::fragments::{TokenBuilder, append_colors};
use super::super::token::{RulesTextErrorKind, RulesTextToken, TermCase};
use super::{decoder, trigger};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    if trigger.event != TriggerEventKind::CombatBlock {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "combat-block trigger",
        ));
    }
    decoder(catalog, ability)?.require_action(ActionKind::ScheduleProgram)?;
    let mut output = TokenBuilder::default();
    match trigger.subject {
        crate::TriggerSubject::AttachedObject => {
            if !ability.traits.contains(&AbilityTrait::UsesAttachedObject) {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "attached combat trigger without attachment use",
                ));
            }
            output.text("Whenever enchanted creature ");
        }
        _ => output.text("Whenever this creature "),
    }
    output.text(match trigger.subject {
        crate::TriggerSubject::Any | crate::TriggerSubject::AttachedObject => {
            "blocks or becomes blocked by "
        }
        crate::TriggerSubject::CombatAttacker => "becomes blocked by ",
        crate::TriggerSubject::CombatBlocker => "blocks ",
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "combat trigger source role",
            ));
        }
    });
    let destroyed_subtype = match &trigger.object_filter {
        Some(TargetPredicate::PermanentTypes(types)) => {
            let creature = catalog.registries.card_types.id_for("Creature").ok_or(
                RulesTextErrorKind::MissingSemanticToken(
                    crate::rules_text::SemanticTokenKind::CardType,
                ),
            )?;
            if types.as_slice() != [creature] {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "combat trigger creature type filter",
                ));
            }
            output.text("a creature");
            None
        }
        Some(TargetPredicate::PermanentColors(colors)) => {
            if colors.is_empty() {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "combat trigger color filter",
                ));
            }
            output.text("a ");
            append_colors(&mut output, colors);
            output.text(" creature");
            None
        }
        Some(predicate @ TargetPredicate::PermanentCharacteristics { required_types, .. })
            if required_types.as_slice()
                == [catalog.registries.card_types.id_for("Creature").ok_or(
                    RulesTextErrorKind::MissingSemanticToken(
                        crate::rules_text::SemanticTokenKind::CardType,
                    ),
                )?]
                && super::combat_destroy_nonblack::has_only_black_color_exclusion(predicate) =>
        {
            output.text("a nonblack creature");
            None
        }
        Some(TargetPredicate::PermanentWithoutSubtypes(subtypes)) => {
            let [subtype] = subtypes.as_slice() else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "one combat trigger excluded subtype",
                ));
            };
            output.text("a non-");
            output.token(RulesTextToken::Subtype(*subtype, TermCase::Canonical));
            output.text(" creature");
            None
        }
        Some(TargetPredicate::PermanentSubtypes(subtypes)) => {
            let [subtype] = subtypes.as_slice() else {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "one combat trigger required subtype",
                ));
            };
            output.text("a ");
            output.token(RulesTextToken::Subtype(*subtype, TermCase::Canonical));
            Some(*subtype)
        }
        _ => {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "combat trigger subtype filter",
            ));
        }
    };
    output.text(
        if trigger.subject == crate::TriggerSubject::AttachedObject {
            ", destroy the other "
        } else {
            ", destroy that "
        },
    );
    if let Some(subtype) = destroyed_subtype {
        output.token(RulesTextToken::Subtype(subtype, TermCase::Canonical));
    } else {
        output.text("creature");
    }
    output.text(" at end of combat.");
    Ok(output.finish())
}
