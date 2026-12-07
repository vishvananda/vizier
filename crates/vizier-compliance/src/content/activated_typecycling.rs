use super::{AbilityAst, ComplianceError, StructuredAbility, ability_ordinal, proto};
use vizier_content_magic::{
    AbilityZone, EffectPlayer, EffectSpec, PermanentType, ResolutionObjectChoiceSpec,
    TargetSpecPredicate, TriggerPlayer, ZoneMoveDestination, ZoneMovePlacement,
};

pub(super) fn structured(
    index: usize,
    ability: &proto::AbilityDefinition,
    mana_cost: vizier_content_magic::ManaCostExpr,
    operation: &proto::TypedOperation,
) -> Result<StructuredAbility, ComplianceError> {
    let [operand] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "typecycling fixture needs one searched type",
        ));
    };
    let (card_types, required_supertypes, required_subtypes) = match operand.kind.as_ref() {
        Some(proto::value::Kind::Subtype(value)) => {
            let subtype = match value.as_str() {
                "wizard" => "Wizard",
                "plains" => "Plains",
                "forest" => "Forest",
                "island" => "Island",
                "mountain" => "Mountain",
                "swamp" => "Swamp",
                _ => {
                    return Err(ComplianceError::unsupported(
                        "unknown typecycling fixture subtype",
                    ));
                }
            };
            (Vec::new(), Vec::new(), vec![subtype.to_owned()])
        }
        Some(proto::value::Kind::CardType(value)) => {
            let kind = match value.as_str() {
                "artifact" => PermanentType::Artifact,
                "creature" => PermanentType::Creature,
                "enchantment" => PermanentType::Enchantment,
                "land" => PermanentType::Land,
                _ => {
                    return Err(ComplianceError::unsupported(
                        "unknown typecycling fixture card type",
                    ));
                }
            };
            (vec![kind], Vec::new(), Vec::new())
        }
        Some(proto::value::Kind::RuleKey(value)) if value == "basic_land" => (
            vec![PermanentType::Land],
            vec!["Basic".to_owned()],
            Vec::new(),
        ),
        _ => {
            return Err(ComplianceError::invalid(
                "typecycling fixture searched type",
            ));
        }
    };
    let mut activation = super::cycling::activation(ability, mana_cost)?;
    activation.resolution_object_choice = Some(Box::new(ResolutionObjectChoiceSpec {
        predicate: TargetSpecPredicate::ZoneCards {
            zone: AbilityZone::Library,
            card_types,
            required_supertypes,
            required_subtypes,
        },
        source_player: TriggerPlayer::AbilityController,
        chooser: TriggerPlayer::AbilityController,
        minimum: 0,
        maximum: 1,
        reveal: true,
    }));
    Ok(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: AbilityAst::ActivatedEffects {
            activation,
            additional_costs: Vec::new(),
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::Primitive(
                vizier_content_magic::EffectPrimitive::SearchRegion {
                    plan: vizier_content_magic::LibrarySearchPlan::Fixed {
                        owner: EffectPlayer::AbilityController,
                        count: 1,
                    },
                    destination: ZoneMoveDestination::PlayerRegion {
                        region: vizier_content_magic::RegionKind::Hand,
                        player: EffectPlayer::AbilityController,
                        placement: ZoneMovePlacement::Top,
                    },
                    optional: false,
                },
            )],
            duration: None,
        },
    })
}
