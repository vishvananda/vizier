use vizier_content_magic::{
    AbilityAst, AbilityZone, EffectPlayer, EffectSpec, LibrarySearchPlan, ObjectSetSelector,
    RegionKind, ResolutionObjectChoiceSpec, TargetSpecPredicate, TriggerPlayer,
    ZoneMoveDestination, ZoneMovePlacement,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use crate::ComplianceError;
use crate::content_support::composed_spell;

pub(super) fn structured(
    operation: &proto::TypedOperation,
) -> Result<Option<AbilityAst>, ComplianceError> {
    match operation.operation_key.as_str() {
        "search_controller_library_to_hand" => {
            if !operation.operands.is_empty() {
                return Err(ComplianceError::invalid(
                    "local library search does not take operands",
                ));
            }
            Ok(Some(composed_spell(
                Vec::new(),
                vec![EffectSpec::Primitive(
                    vizier_content_magic::EffectPrimitive::SearchRegion {
                        plan: LibrarySearchPlan::Fixed {
                            owner: EffectPlayer::AbilityController,
                            count: 1,
                        },
                        destination: ZoneMoveDestination::PlayerRegion {
                            region: RegionKind::Hand,
                            player: EffectPlayer::AbilityController,
                            placement: ZoneMovePlacement::Top,
                        },
                        optional: false,
                    },
                )],
                None,
            )))
        }
        "search_controller_library_to_battlefield" => {
            let [subtype] = operation.operands.as_slice() else {
                return Err(ComplianceError::invalid(
                    "local filtered library search requires one subtype",
                ));
            };
            Ok(Some(subtype_search_to_battlefield(
                super::target_subtype_operand(subtype)?,
            )))
        }
        _ => Ok(None),
    }
}

/// Searches the controller's library for one card of `subtype`, puts it onto
/// the battlefield, then shuffles.
fn subtype_search_to_battlefield(subtype: String) -> AbilityAst {
    let mut ability = composed_spell(
        Vec::new(),
        vec![
            EffectSpec::Primitive(vizier_content_magic::EffectPrimitive::MoveObjectSet {
                choice: vizier_content_magic::ObjectSetChoice::All,
                selection: vizier_content_magic::MagicMovementSetSelection {
                    selector: ObjectSetSelector {
                        color: None,
                        color_negated: false,
                        region: RegionKind::Library,
                        region_owner: Some(EffectPlayer::AbilityController),
                        permanent_types: Vec::new(),
                        controller: None,
                        owner: None,
                        required_subtypes: vec![subtype.clone()],
                        excluded_subtypes: Vec::new(),
                        excluded_keywords: Vec::new(),
                        nontoken: false,
                        tapped: None,
                        tap_history: vizier_content_magic::ObjectSetTapHistory::Any,
                        original_expansion: None,
                        exclude_source: false,
                    },
                    object_owner: None,
                },
                destination: ZoneMoveDestination::SourceControllerBattlefield,
            }),
            EffectSpec::Primitive(vizier_content_magic::EffectPrimitive::ShuffleRegion {
                region: vizier_content_magic::MagicLibraryRegion {
                    player: EffectPlayer::AbilityController,
                },
            }),
        ],
        None,
    );
    if let AbilityAst::SpellEffects(spell) = &mut ability {
        spell.resolution_object_choice = Some(Box::new(ResolutionObjectChoiceSpec {
            predicate: TargetSpecPredicate::ZoneCards {
                zone: AbilityZone::Library,
                card_types: Vec::new(),
                required_supertypes: Vec::new(),
                required_subtypes: vec![subtype],
            },
            source_player: TriggerPlayer::AbilityController,
            chooser: TriggerPlayer::AbilityController,
            minimum: 0,
            maximum: 1,
            reveal: true,
        }));
    }
    ability
}
