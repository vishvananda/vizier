use super::{
    AbilityDefinition, AbilityKind, AbilityTrait, CanonicalAbility, ProgramDecoder, RulesTextBlock,
    RulesTextBlockSource, RulesTextErrorKind, RulesTextRenderer, TokenBuilder, target_phrase,
};

impl RulesTextRenderer<'_> {
    pub(super) fn render_aura(
        &self,
        canonical: &CanonicalAbility,
        ability: &AbilityDefinition,
    ) -> Result<RulesTextBlock, RulesTextErrorKind> {
        let [target] = ability.targets.as_slice() else {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "one Aura target group",
            ));
        };
        if canonical.kind != AbilityKind::Spell
            || target.minimum != 1
            || target.maximum != 1
            || !target.distinct
            || !ability.traits.contains(&AbilityTrait::AuraSpell)
        {
            return Err(RulesTextErrorKind::InvalidProgramShape(
                "single-target Aura spell",
            ));
        }
        let program = ability
            .programs
            .resolution
            .and_then(|id| self.catalog.program(id))
            .ok_or(RulesTextErrorKind::InvalidProgramShape(
                "Aura resolution program",
            ))?;
        ProgramDecoder::new(program)?.validate_target_only()?;
        let mut tokens = TokenBuilder::default();
        tokens.text("Enchant ");
        tokens.extend(aura_target_phrase(self.catalog, target)?);
        Ok(RulesTextBlock {
            source: RulesTextBlockSource::Ability(canonical.id),
            tokens: tokens.finish(),
        })
    }

    pub(super) fn mechanic_name<'b>(&'b self, ability: &AbilityDefinition) -> Option<&'b str> {
        super::super::artifact_animation_render::mechanic_name(self.catalog, ability).map(
            |mechanic| {
                super::super::hellbent_render::activation_body_mechanic(mechanic)
                    .or_else(|| {
                        super::super::activation_count_render::presentation(mechanic)
                            .map(|(_, body)| body)
                    })
                    .unwrap_or(mechanic)
            },
        )
    }
}

/// Enchant uses a bare subtype as its noun, rather than "Mountain permanent".
pub(super) fn aura_target_phrase(
    catalog: &crate::DefinitionCatalog,
    target: &crate::TargetGroupDefinition,
) -> Result<Vec<super::RulesTextToken>, RulesTextErrorKind> {
    use crate::{TargetControllerRelation, TargetOwnerRelation, TargetPredicate};

    if let TargetPredicate::ObjectNumericComparison(comparison) = &target.predicate
        && comparison.role == crate::TargetObjectRole::Permanent
        && comparison.value == crate::TargetNumericValue::ManaValue
        && comparison.comparison == crate::TargetComparison::LessThanOrEqual
        && let crate::NumberExpr::Constant(bound) = &comparison.operand
    {
        let mut unbounded = target.clone();
        unbounded.predicate = if comparison.required_types.is_empty() {
            TargetPredicate::Permanent
        } else {
            TargetPredicate::PermanentTypes(comparison.required_types.clone())
        };
        let mut tokens = TokenBuilder::default();
        tokens.extend(target_phrase(catalog, &unbounded)?);
        tokens.text(" with mana value ");
        tokens.token(crate::rules_text::fragments::number(
            *bound,
            crate::rules_text::NumberStyle::Digits,
        ));
        tokens.text(" or less");
        return Ok(tokens.finish());
    }

    if let TargetPredicate::PermanentCharacteristics {
        required_types,
        required_supertypes,
        required_subtypes,
        required_keywords,
        required_colors,
        excluded_types,
        excluded_colors,
        excluded_supertypes,
        excluded_subtypes,
        excluded_keywords,
        controller,
        owner: TargetOwnerRelation::Any,
        nontoken: false,
        attacking: None,
        exclude_source: false,
        comparisons,
    } = &target.predicate
        && required_types.is_empty()
        && required_supertypes.is_empty()
        && required_subtypes.len() == 1
        && required_keywords.is_empty()
        && required_colors.is_empty()
        && excluded_types.is_empty()
        && excluded_colors.is_empty()
        && excluded_supertypes.is_empty()
        && excluded_subtypes.is_empty()
        && excluded_keywords.is_empty()
        && comparisons.is_empty()
    {
        let mut subtype_target = target.clone();
        subtype_target.predicate = TargetPredicate::PermanentSubtypes(required_subtypes.clone());
        let mut tokens = TokenBuilder::default();
        tokens.extend(target_phrase(catalog, &subtype_target)?);
        tokens.text(match controller {
            TargetControllerRelation::Any => "",
            TargetControllerRelation::SourceController => " you control",
            TargetControllerRelation::OpponentOfSourceController => " an opponent controls",
            TargetControllerRelation::NotSourceController => " you don't control",
            TargetControllerRelation::ControllerControlsBasicLand(_) => {
                return target_phrase(catalog, target);
            }
        });
        return Ok(tokens.finish());
    }
    if let TargetPredicate::PermanentTypeColors { card_types, colors } = &target.predicate
        && colors.as_slice() == [crate::ManaColor::White, crate::ManaColor::Green]
    {
        let mut out = TokenBuilder::default();
        out.text("green or white ");
        let mut bare = target.clone();
        bare.predicate = TargetPredicate::PermanentTypes(card_types.clone());
        out.extend(target_phrase(catalog, &bare)?);
        return Ok(out.finish());
    }
    target_phrase(catalog, target)
}
