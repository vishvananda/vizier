//! Exact decoding of the fixed, ordered resource sequence used by mixed mana.
use super::{
    AbilityDefinition, AbilityKind, CanonicalAbility, ManaSymbol, RulesTextBlock,
    RulesTextBlockSource, RulesTextErrorKind, RulesTextRenderer, RulesTextToken, TokenBuilder,
    ability_activation_prefix, activation_suffix,
};
use crate::ManaKind;
use vizier_rules::{ActionKind, Operation, Program, ProgramKind, ValueType};

fn fixed_resources(program: &Program) -> Option<Vec<ManaKind>> {
    let [player] = program.parameters.as_slice() else {
        return None;
    };
    if player.value_type != ValueType::Player
        || !program.captures.is_empty()
        || !matches!(
            program.kind,
            ProgramKind::ActivatedCost | ProgramKind::Resolution
        )
    {
        return None;
    }
    let (Operation::Return, operations) = program.operations.split_last()? else {
        return None;
    };
    // Uniform outputs retain their existing decoder and representation.
    if operations.len() < 6 || operations.len() % 3 != 0 {
        return None;
    }
    operations
        .as_chunks::<3>()
        .0
        .iter()
        .map(|chunk| {
            let [
                Operation::ConstInt { out: kind, value },
                Operation::ConstInt {
                    out: amount,
                    value: 1,
                },
                Operation::ApplyAction {
                    kind: ActionKind::AddResource,
                    inputs,
                    continuation_slot: None,
                    item_bound: 1,
                },
            ] = chunk
            else {
                return None;
            };
            if inputs.as_slice() != [*player, *kind, *amount] {
                return None;
            }
            super::super::decode_support::decode_mana_kind(*value).ok()
        })
        .collect()
}

impl RulesTextRenderer<'_> {
    pub(super) fn render_fixed_mana(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<Option<RulesTextBlock>, RulesTextErrorKind> {
        let Some(mana) = ability
            .programs
            .resolution
            .and_then(|id| self.catalog.program(id))
            .and_then(fixed_resources)
        else {
            return Ok(None);
        };
        let face = self
            .ability_source(ability.owner)
            .ok_or(RulesTextErrorKind::MissingFace)?;
        let mut tokens = TokenBuilder::default();
        if canonical.kind == AbilityKind::Activated {
            tokens.extend(ability_activation_prefix(self.catalog, face, ability)?);
        } else if canonical.kind != AbilityKind::Spell {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "activated or spell mana ability",
            ));
        }
        tokens.text("Add ");
        for kind in mana {
            tokens.token(RulesTextToken::ManaSymbol(ManaSymbol::Kind(kind)));
        }
        tokens.text(".");
        if let Some(activation) = &ability.activation {
            tokens.extend(activation_suffix(self.catalog, face, activation));
        }
        Ok(Some(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: tokens.finish(),
        }))
    }
}
