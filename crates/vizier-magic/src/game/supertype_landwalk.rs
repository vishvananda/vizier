use super::{MagicEngine, PlayerId};
use vizier_content_magic::LandwalkLandQuality;

struct LandSupertypes {
    is_basic: bool,
    is_legendary: bool,
    is_snow: bool,
}

fn matches_land(quality: LandwalkLandQuality, is_land: bool, supertypes: &LandSupertypes) -> bool {
    is_land
        && match quality {
            LandwalkLandQuality::Legendary => supertypes.is_legendary,
            LandwalkLandQuality::Nonbasic => !supertypes.is_basic,
            LandwalkLandQuality::Snow => supertypes.is_snow,
        }
}

impl MagicEngine {
    pub(in crate::game) fn controls_land_quality(
        &self,
        player: PlayerId,
        quality: LandwalkLandQuality,
    ) -> bool {
        let catalog = self.pack.catalog();
        let Some(land) = catalog.registries.card_types.id_for("Land") else {
            return false;
        };
        let basic = catalog.registries.supertypes.id_for("Basic");
        let legendary = catalog.registries.supertypes.id_for("Legendary");
        let snow = catalog.registries.supertypes.id_for("Snow");
        self.objects_in(self.location(crate::state::ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .any(|object| {
                self.current_characteristics_shared(object)
                    .is_ok_and(|current| {
                        let supertypes = &current.type_line.supertypes;
                        matches_land(
                            quality,
                            current.type_line.card_types.contains(&land)
                                && current.controller == Some(player),
                            &LandSupertypes {
                                is_basic: basic.is_some_and(|kind| supertypes.contains(&kind)),
                                is_legendary: legendary
                                    .is_some_and(|kind| supertypes.contains(&kind)),
                                is_snow: snow.is_some_and(|kind| supertypes.contains(&kind)),
                            },
                        )
                    })
            })
    }
}

#[cfg(test)]
pub(crate) fn assert_contract() {
    let cases = [
        (
            LandwalkLandQuality::Legendary,
            true,
            false,
            true,
            false,
            true,
        ),
        (
            LandwalkLandQuality::Legendary,
            true,
            false,
            false,
            false,
            false,
        ),
        (
            LandwalkLandQuality::Nonbasic,
            true,
            false,
            false,
            false,
            true,
        ),
        (
            LandwalkLandQuality::Nonbasic,
            true,
            true,
            false,
            false,
            false,
        ),
        (LandwalkLandQuality::Snow, true, true, false, true, true),
        (LandwalkLandQuality::Snow, true, false, false, false, false),
        (
            LandwalkLandQuality::Nonbasic,
            false,
            false,
            false,
            false,
            false,
        ),
    ];
    for (quality, is_land, is_basic, is_legendary, is_snow, expected) in cases {
        assert_eq!(
            matches_land(
                quality,
                is_land,
                &LandSupertypes {
                    is_basic,
                    is_legendary,
                    is_snow
                }
            ),
            expected
        );
    }
}
