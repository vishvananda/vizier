const fn ability_zone(region: RegionKind) -> AbilityZone {
    match region {
        RegionKind::Library => AbilityZone::Library,
        RegionKind::Hand => AbilityZone::Hand,
        RegionKind::Graveyard => AbilityZone::Graveyard,
        RegionKind::Battlefield => AbilityZone::Battlefield,
        RegionKind::Stack => AbilityZone::Stack,
        RegionKind::Exile => AbilityZone::Exile,
        RegionKind::Command => AbilityZone::Command,
        RegionKind::Ante => AbilityZone::Ante,
    }
}
