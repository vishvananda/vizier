//! Mana-ability rendering: the renderer methods that decode a mana program and
//! describe the symbols and land abilities it produces.

use super::super::decode_support::decode_mana_kind;
#[allow(
    clippy::wildcard_imports,
    reason = "this renderer shard shares its parent module's entry points"
)]
use super::*;
use vizier_rules::{ActionKind, Operation, QueryKind, ValueType};

impl RulesTextRenderer<'_> {
    pub(super) fn render_land_qualified_mana(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let face = self
            .ability_source(ability.owner)
            .ok_or(RulesTextErrorKind::MissingFace)?;
        let activation =
            ability
                .activation
                .as_ref()
                .ok_or(RulesTextErrorKind::InvalidProgramShape(
                    "opponent-land mana activation",
                ))?;
        if canonical.kind != AbilityKind::Activated || !activation.is_mana_ability {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "activated opponent-land mana ability",
            ));
        }
        let program = ability
            .programs
            .resolution
            .and_then(|id| self.catalog.program(id))
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "opponent-land mana resolution program",
            ))?;
        let scope = crate::land_mana_scope(program).ok_or(
            RulesTextErrorKind::InvalidProgramShape("land-qualified mana resolution program"),
        )?;
        let mut tokens = TokenBuilder::default();
        tokens.extend(ability_activation_prefix(self.catalog, face, ability)?);
        tokens.text(
            if activation
                .mana_kind_choices
                .contains(&crate::ManaKind::Colorless)
            {
                "Add one mana of any type that "
            } else {
                "Add one mana of any color that "
            },
        );
        tokens.text(match scope {
            vizier_rules::LandManaScope::Opponent => "a land an opponent controls",
            vizier_rules::LandManaScope::Controller => "a land you control",
            vizier_rules::LandManaScope::ControllerBasic => "a basic land you control",
            vizier_rules::LandManaScope::ControllerGate => "a Gate you control",
        });
        tokens.text(" could produce.");
        tokens.extend(activation_suffix(self.catalog, face, activation));
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: tokens.finish(),
        })
    }

    pub(super) fn render_mana(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        if self.mechanic_name(ability) == Some("mana.add_counted")
            && let Some(block) = self.render_fixed_mana(canonical, ability)?
        {
            return Ok(block);
        }
        let face = self
            .ability_source(ability.owner)
            .ok_or(RulesTextErrorKind::MissingFace)?;
        let activation = ability.activation.as_ref();
        let mana = self.decode_mana(ability)?;
        if mana.amount <= 0 {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "positive mana amount",
            ));
        }
        let mut tokens = TokenBuilder::default();
        if canonical.kind == AbilityKind::Activated {
            activation.ok_or(RulesTextErrorKind::InvalidProgramShape(
                "activated mana ability",
            ))?;
            tokens.extend(ability_activation_prefix(self.catalog, face, ability)?);
        } else if canonical.kind != AbilityKind::Spell {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "activated or spell mana ability",
            ));
        }
        tokens.text("Add ");
        if let Some(kind) = mana.kind {
            for _ in 0..mana.amount {
                tokens.token(RulesTextToken::ManaSymbol(ManaSymbol::Kind(kind)));
            }
        } else {
            if activation.is_none_or(|value| value.mana_kind_choices.is_empty()) {
                return Err(RulesTextErrorKind::InvalidProgramShape(
                    "registered mana-kind choices",
                ));
            }
            let choices = &activation
                .expect("validated mana choices")
                .mana_kind_choices;
            if super::super::mana_render::is_any_color_choice(choices) {
                tokens.token(RulesTextToken::Number(super::super::token::NumberToken {
                    expression: crate::NumberExpr::Constant(mana.amount),
                    style: super::super::token::NumberStyle::Word,
                }));
                tokens.text(if mana.amount == 1 {
                    " mana of any color"
                } else {
                    " mana of any one color"
                });
            } else {
                for (choice_index, kind) in choices.iter().enumerate() {
                    if choice_index > 0 {
                        tokens.text(" or ");
                    }
                    for _ in 0..mana.amount {
                        tokens.token(RulesTextToken::ManaSymbol(ManaSymbol::Kind(*kind)));
                    }
                }
            }
        }
        tokens.text(".");
        if self.mechanic_name(ability) == Some("mana.and_next_untap") {
            tokens.text(" ");
            tokens.extend(super::super::fragments::source_subject(
                self.catalog,
                face,
                ability,
                true,
            ));
            tokens.text(" doesn't untap during your next untap step.");
        }
        if self.mechanic_name(ability) == Some("mana.and_controller_damage") {
            let program = ability
                .programs
                .resolution
                .and_then(|id| self.catalog.program(id))
                .ok_or(RulesTextErrorKind::InvalidProgramShape(
                    "mana resolution program",
                ))?;
            let decoder = ProgramDecoder::new(program)?;
            let damage = decoder.mana_controller_damage()?;
            tokens.text(" ");
            tokens.extend(super::super::fragments::source_subject(
                self.catalog,
                face,
                ability,
                true,
            ));
            tokens.text(" deals ");
            tokens.token(RulesTextToken::Number(super::super::token::NumberToken {
                expression: damage,
                style: super::super::token::NumberStyle::Digits,
            }));
            tokens.text(" damage to you.");
        }
        if self.mechanic_name(ability) == Some("mana.add_one_color_choice_and_schedule_control") {
            tokens.text(
                " An opponent gains control of this land at the beginning of the next end step.",
            );
        }

        if let Some(activation) = activation {
            tokens.extend(activation_suffix(self.catalog, face, activation));
        }
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: tokens.finish(),
        })
    }

    pub(super) fn render_mana_from_source_counter(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let face = self
            .ability_source(ability.owner)
            .ok_or(RulesTextErrorKind::MissingFace)?;
        let program = ability
            .programs
            .resolution
            .and_then(|id| self.catalog.program(id))
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "source-counter mana resolution program",
            ))?;
        let decoder = ProgramDecoder::new(program)?;
        let [player, source] = program.parameters.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source-counter mana parameters",
            ));
        };
        if player.value_type != ValueType::Player || source.value_type != ValueType::Target {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source-counter mana parameter types",
            ));
        }
        let (counter_register, amount) = program
            .operations
            .iter()
            .find_map(|operation| {
                let Operation::Query {
                    out,
                    kind: QueryKind::ObjectCounterCount,
                    inputs,
                } = operation
                else {
                    return None;
                };
                let [query_source, counter] = inputs.as_slice() else {
                    return None;
                };
                (*query_source == *source).then_some((*counter, *out))
            })
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "source-counter mana query",
            ))?;
        let [recipient, resource, queried_amount] = decoder.action(ActionKind::AddResource)? else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source-counter mana action",
            ));
        };
        if *recipient != *player || *queried_amount != amount {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "source-counter mana action operands",
            ));
        }
        let counter = crate::CounterKind::from_runtime_tag(decoder.integer(counter_register)?)
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "source-counter mana counter",
            ))?;
        let kind = decode_mana_kind(decoder.integer(*resource)?)?;
        let mut output = TokenBuilder::default();
        output.extend(ability_activation_prefix(self.catalog, face, ability)?);
        output.text("Add ");
        super::super::mana_render::append_mana_per_source_counter(
            &mut output,
            self.catalog,
            face,
            kind,
            counter,
        );
        output.text(".");
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: output.finish(),
        })
    }

    pub(super) fn render_mana_choices(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let face = self
            .ability_source(ability.owner)
            .ok_or(RulesTextErrorKind::MissingFace)?;
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: super::super::mana_render::render_choices(self.catalog, face, ability)?,
        })
    }

    pub(super) fn is_land_face(&self, face: AbilitySource<'_>) -> bool {
        self.catalog
            .registries
            .card_types
            .id_for("Land")
            .is_some_and(|land| face.type_line.card_types.contains(&land))
    }

    pub(in crate::rules_text) fn decode_mana(
        &self,
        ability: &AbilityDefinition,
    ) -> Result<super::super::decode::DecodedMana, RulesTextErrorKind> {
        let program = ability
            .programs
            .resolution
            .and_then(|id| self.catalog.program(id))
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "mana resolution program",
            ))?;
        ProgramDecoder::new(program)?.add_resource()
    }

    pub(super) fn land_mana_abilities(&self, face: AbilitySource<'_>) -> Vec<AbilityDefId> {
        face.abilities
            .iter()
            .copied()
            .filter(|id| {
                self.catalog
                    .ability(*id)
                    .is_some_and(|ability| self.is_groupable_land_mana_ability(face, ability))
            })
            .collect()
    }

    pub(super) fn is_groupable_land_mana_ability(
        &self,
        face: AbilitySource<'_>,
        ability: &AbilityDefinition,
    ) -> bool {
        if !self.is_land_face(face) {
            return false;
        }
        let Some(mechanic) = self.catalog.registries.mechanics.id_for("mana.add_one") else {
            return false;
        };
        ability.mechanic == mechanic
            && ability
                .activation
                .as_ref()
                .is_some_and(|activation| activation.mana_spend_restrictions.is_empty())
    }
}
