//! Canonical and effective room text share the ordinary effect renderer.
use super::{
    CurrentRulesTextError, CurrentRulesTextReport, RulesTextBlock, RulesTextBlockSource,
    RulesTextErrorKind, RulesTextRenderReport, RulesTextRenderer, RulesTextSubstitution,
    RulesTextToken,
};
use crate::{
    AbilityDefId, AbilityKind, CardDefId, CardNameId, DefinitionCatalog, FaceDefId,
    KeywordAbilityId, TriggerEventKind,
};
use vizier_rules::ProgramKind;

impl RulesTextRenderer<'_> {
    fn room_effect_catalog(&self) -> Result<DefinitionCatalog, RulesTextErrorKind> {
        let mut effects = self.catalog.clone();
        effects.dungeons.clear();
        for dungeon in self.catalog.dungeons.values() {
            for room in dungeon.rooms() {
                let ability = effects
                    .abilities
                    .get_mut(room.ability.index() as usize)
                    .ok_or(RulesTextErrorKind::MissingAbility)?;
                if ability.kind != AbilityKind::Triggered
                    || ability.trigger.as_ref().map(|trigger| trigger.event)
                        != Some(TriggerEventKind::DungeonRoomEntered(room.id))
                {
                    return Err(RulesTextErrorKind::InvalidProgramShape(
                        "dungeon room entry trigger",
                    ));
                }
                // Only the implicit entry context changes. Decode the effect
                // from its existing IR through the ordinary spell renderer.
                ability.kind = AbilityKind::Spell;
                ability.trigger = None;
                if let Some(id) = ability.programs.resolution {
                    let mut program = effects.programs.get(id.index() as usize).cloned().ok_or(
                        RulesTextErrorKind::InvalidProgramShape("dungeon room resolution program"),
                    )?;
                    program.kind = ProgramKind::Resolution;
                    // A room and an ordinary trigger may share their IR row.
                    // Rebind only the room; preserve all other users' context.
                    let index = u32::try_from(effects.programs.index_extent()).map_err(|_| {
                        RulesTextErrorKind::InvalidProgramShape("room renderer program capacity")
                    })?;
                    ability.programs.resolution = Some(crate::ProgramId::from_index(index));
                    effects.programs.push(program);
                }
            }
        }
        Ok(effects)
    }

    fn label_room_blocks(&self, blocks: &mut [RulesTextBlock]) {
        for block in blocks {
            if let RulesTextBlockSource::Ability(id) = block.source
                && let Some(room) = self
                    .catalog
                    .dungeons
                    .values()
                    .flat_map(crate::dungeon::DungeonDefinition::rooms)
                    .find(|room| room.ability == id)
            {
                block
                    .tokens
                    .insert(0, RulesTextToken::Text(format!("{} — ", room.label)));
            }
        }
    }

    pub(super) fn render_dungeon(&self, card: CardDefId, face: FaceDefId) -> RulesTextRenderReport {
        if !self.catalog.dungeons.contains_key(&card) {
            return super::coverage::card_error(card, RulesTextErrorKind::MissingCard);
        }
        let effects = match self.room_effect_catalog() {
            Ok(effects) => effects,
            Err(error) => return super::coverage::card_error(card, error),
        };
        let mut report =
            RulesTextRenderer::new(&effects, self.reminder_policy).render_face(card, face);
        self.label_room_blocks(&mut report.blocks);
        if self
            .catalog
            .registries
            .subtypes
            .id_for("Undercity")
            .is_some_and(|id| {
                self.catalog
                    .face(face)
                    .is_some_and(|f| f.type_line.subtypes.contains(&id))
            })
            && let Some(block) = report.blocks.first_mut()
        {
            block.tokens.insert(
                0,
                RulesTextToken::Text(
                    "You can't enter this dungeon unless you \"venture into Undercity.\"\n"
                        .to_owned(),
                ),
            );
        }
        report
    }

    pub(super) fn render_current_dungeon(
        &self,
        name: CardNameId,
        abilities: &[AbilityDefId],
        keywords: &[KeywordAbilityId],
        substitutions: &[RulesTextSubstitution],
    ) -> Option<CurrentRulesTextReport> {
        if self.catalog.dungeons.is_empty()
            || !abilities.iter().any(|id| {
                self.catalog
                    .ability(*id)
                    .and_then(|ability| ability.trigger.as_ref())
                    .is_some_and(|trigger| {
                        matches!(trigger.event, TriggerEventKind::DungeonRoomEntered(_))
                    })
            })
        {
            return None;
        }
        let effects = match self.room_effect_catalog() {
            Ok(effects) => effects,
            Err(kind) => {
                return Some(CurrentRulesTextReport {
                    blocks: Vec::new(),
                    errors: vec![CurrentRulesTextError {
                        ability: None,
                        kind,
                    }],
                });
            }
        };
        let mut report = RulesTextRenderer::new(&effects, self.reminder_policy).render_current(
            name,
            abilities,
            keywords,
            substitutions,
        );
        self.label_room_blocks(&mut report.blocks);
        let restricted = self
            .catalog
            .registries
            .subtypes
            .id_for("Undercity")
            .is_some_and(|subtype| {
                self.catalog.dungeons.values().any(|dungeon| {
                    dungeon
                        .rooms()
                        .any(|room| abilities.contains(&room.ability))
                        && self.catalog.card(dungeon.card()).is_some_and(|card| {
                            card.faces.iter().any(|face| {
                                self.catalog
                                    .face(*face)
                                    .is_some_and(|face| face.type_line.subtypes.contains(&subtype))
                            })
                        })
                })
            });
        if restricted && let Some(block) = report.blocks.first_mut() {
            block.tokens.insert(
                0,
                RulesTextToken::Text(
                    "You can't enter this dungeon unless you \"venture into Undercity.\"\n"
                        .to_owned(),
                ),
            );
        }
        Some(report)
    }
}
