//! Exact operands and surrounding metadata for owned attached-Aura returns.

use super::decode::ProgramDecoder;
use super::token::RulesTextErrorKind;
use crate::{
    AbilityDefinition, AbilityKind, AbilityPrograms, AbilityTrait, AbilityZone, ColorSet,
    DefinitionCatalog, ManaColor, TargetChooser, TargetGroupDefinition, TargetPredicate,
};
use std::collections::BTreeSet;
use vizier_rules::{ActionKind, Operation, ProgramKind, ValueType};

impl ProgramDecoder<'_> {
    pub(in crate::rules_text) fn owned_aura_return(
        &self,
        catalog: &DefinitionCatalog,
        ability: &AbilityDefinition,
    ) -> Result<Vec<ManaColor>, RulesTextErrorKind> {
        let invalid = || RulesTextErrorKind::InvalidProgramShape("owned attached-Aura return");
        let resolution = ability.programs.resolution.ok_or_else(invalid)?;
        if !crate::ability_contract::unstaged_metadata(ability)
            || ability.kind != AbilityKind::Spell
            || ability.active_zones.zones.as_slice() != [AbilityZone::Stack]
            || ability.traits != BTreeSet::from([AbilityTrait::SpellAbility])
            || ability.trigger.is_some()
            || !ability.static_contributions.is_empty()
            || !ability.captures.is_empty()
            || ability.programs
                != (AbilityPrograms {
                    resolution: Some(resolution),
                    ..AbilityPrograms::default()
                })
            || ability.targets.as_slice()
                != [TargetGroupDefinition {
                    maximum_source_counter: None,
                    minimum: 1,
                    maximum: 1,
                    distinct: true,
                    chooser: TargetChooser::AbilityController,
                    predicate: TargetPredicate::PermanentTypes(vec![
                        catalog
                            .registries
                            .card_types
                            .id_for("Creature")
                            .ok_or_else(invalid)?,
                    ]),
                }]
        {
            return Err(invalid());
        }
        let [target, player] = self.program.parameters.as_slice() else {
            return Err(invalid());
        };
        let [
            Operation::ValidateTarget {
                target: validated,
                target_spec: 1,
            },
            Operation::ConstInt { out: colors, value },
            Operation::ApplyAction {
                kind: ActionKind::ReturnTargetAndOwnedAurasToOwnersHands,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] = self.program.operations.as_slice()
        else {
            return Err(invalid());
        };
        if self.program.kind != ProgramKind::Resolution
            || self.program.version != vizier_rules::IR_VERSION
            || self.program.continuation_version != vizier_rules::CONTINUATION_VERSION
            || !self.program.captures.is_empty()
            || target.value_type != ValueType::Target
            || player.value_type != ValueType::Player
            || colors.value_type != ValueType::Int
            || validated != target
            || inputs.as_slice() != [*target, *player, *colors]
        {
            return Err(invalid());
        }
        let colors = u8::try_from(*value)
            .ok()
            .filter(|bits| *bits != 0)
            .and_then(|bits| ColorSet::from_bits(bits).ok())
            .ok_or_else(invalid)?;
        Ok([
            ManaColor::White,
            ManaColor::Blue,
            ManaColor::Black,
            ManaColor::Red,
            ManaColor::Green,
        ]
        .into_iter()
        .filter(|color| colors.contains(*color))
        .collect())
    }
}
