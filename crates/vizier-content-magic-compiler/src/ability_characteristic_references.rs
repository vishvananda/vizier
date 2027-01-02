// Reference discovery for computed characteristics and subtype iterators.
fn characteristic_permanent_types(
    power: Option<&CharacteristicExpression>,
    toughness: Option<&CharacteristicExpression>,
) -> Vec<PermanentType> {
    let mut types = Vec::new();
    for expression in power.into_iter().chain(toughness) {
        for_each_characteristic_count(expression, &mut |count| {
            let permanent_type = match count {
                CharacteristicCount::BattlefieldCreaturesNamedSource
                | CharacteristicCount::SourceControllerCreatures
                | CharacteristicCount::SourceControllerNonWallCreatures
                | CharacteristicCount::ChosenPlayerCreatures
                | CharacteristicCount::AllGraveyardCreatureCards
                | CharacteristicCount::SourceControllerGraveyardCreatureCards
                | CharacteristicCount::OtherCreaturesSharingCreatureType
                | CharacteristicCount::OtherControlledCreaturesSharingName => {
                    Some(PermanentType::Creature)
                }
                CharacteristicCount::AllGraveyardArtifactCards
                | CharacteristicCount::OpponentsArtifacts
                | CharacteristicCount::SourceControllerArtifacts => Some(PermanentType::Artifact),
                CharacteristicCount::SourceControllerEnchantments => {
                    Some(PermanentType::Enchantment)
                }
                CharacteristicCount::SourceControllerSwamps
                | CharacteristicCount::SourceControllerLands
                | CharacteristicCount::SourceControllerForests
                | CharacteristicCount::SourceControllerSnowLands
                | CharacteristicCount::SourceControllerBasicLandTypes
                | CharacteristicCount::SourceControllerOrAttackingDefenderForests => {
                    Some(PermanentType::Land)
                }
                CharacteristicCount::OpponentsSwamps => Some(PermanentType::Land),
                CharacteristicCount::OwnManaSymbols(_)
                | CharacteristicCount::ControllerGraveyardManaSymbols(_)
                | CharacteristicCount::ControllerPermanentManaSymbols(_)
                | CharacteristicCount::SourceControllerColors
                | CharacteristicCount::SourceControllerColor(_)
                | CharacteristicCount::SourceControllerMonocolor(_)
                | CharacteristicCount::CraftedMaterialColors
                | CharacteristicCount::CraftedMaterialColor(_)
                | CharacteristicCount::SourceControllerGraveyardCards
                | CharacteristicCount::SourceControllerGraveyardInstantOrSorceryCards
                | CharacteristicCount::AllGraveyardCardTypes
                | CharacteristicCount::AllGraveyardCards
                | CharacteristicCount::OpponentsWhiteNontokenPermanentsAndGraveyardCards
                | CharacteristicCount::ActivePlayerChosenColorNontokenPermanents
                | CharacteristicCount::ManaSpentToCast
                | CharacteristicCount::SourceControllerHandSize
                | CharacteristicCount::AttachedAurasAndEquipment
                | CharacteristicCount::AttachedEquipment
                | CharacteristicCount::OwnColors
                | CharacteristicCount::OwnBushidoValue => None,
            };
            if let Some(permanent_type) = permanent_type {
                types.push(permanent_type);
            }
        });
    }
    types.sort_unstable();
    types.dedup();
    types
}

fn characteristic_subtypes<'a>(
    power: Option<&'a CharacteristicExpression>,
    toughness: Option<&'a CharacteristicExpression>,
) -> Vec<&'a str> {
    let mut subtypes = Vec::new();
    {
        let mut collect = |count| match count {
            CharacteristicCount::SourceControllerNonWallCreatures => subtypes.push("Wall"),
            CharacteristicCount::SourceControllerSwamps | CharacteristicCount::OpponentsSwamps => {
                subtypes.push("Swamp");
            }
            CharacteristicCount::SourceControllerForests => subtypes.push("Forest"),
            CharacteristicCount::SourceControllerOrAttackingDefenderForests => {
                subtypes.push("Forest");
            }
            CharacteristicCount::SourceControllerCreatures
            | CharacteristicCount::SourceControllerLands
            | CharacteristicCount::SourceControllerSnowLands
            | CharacteristicCount::SourceControllerBasicLandTypes
            | CharacteristicCount::BattlefieldCreaturesNamedSource
            | CharacteristicCount::OpponentsArtifacts
            | CharacteristicCount::SourceControllerEnchantments
            | CharacteristicCount::SourceControllerArtifacts
            | CharacteristicCount::ChosenPlayerCreatures
            | CharacteristicCount::AllGraveyardCreatureCards
            | CharacteristicCount::AllGraveyardArtifactCards
            | CharacteristicCount::SourceControllerGraveyardCreatureCards
            | CharacteristicCount::OwnManaSymbols(_)
            | CharacteristicCount::ControllerGraveyardManaSymbols(_)
            | CharacteristicCount::ControllerPermanentManaSymbols(_)
            | CharacteristicCount::SourceControllerColors
            | CharacteristicCount::SourceControllerColor(_)
            | CharacteristicCount::SourceControllerMonocolor(_)
            | CharacteristicCount::CraftedMaterialColors
            | CharacteristicCount::CraftedMaterialColor(_)
            | CharacteristicCount::SourceControllerGraveyardCards
            | CharacteristicCount::SourceControllerGraveyardInstantOrSorceryCards
            | CharacteristicCount::AllGraveyardCardTypes
            | CharacteristicCount::AllGraveyardCards
            | CharacteristicCount::OpponentsWhiteNontokenPermanentsAndGraveyardCards
            | CharacteristicCount::ActivePlayerChosenColorNontokenPermanents
            | CharacteristicCount::ManaSpentToCast
            | CharacteristicCount::SourceControllerHandSize
            | CharacteristicCount::AttachedAurasAndEquipment
            | CharacteristicCount::OtherCreaturesSharingCreatureType
            | CharacteristicCount::OtherControlledCreaturesSharingName
            | CharacteristicCount::AttachedEquipment
            | CharacteristicCount::OwnColors
            | CharacteristicCount::OwnBushidoValue => {}
        };
        if let Some(power) = power {
            for_each_characteristic_count(power, &mut collect);
        }
        if let Some(toughness) = toughness {
            for_each_characteristic_count(toughness, &mut collect);
        }
    }
    if let Some(power) = power {
        collect_characteristic_subtypes(power, &mut subtypes);
    }
    if let Some(toughness) = toughness {
        collect_characteristic_subtypes(toughness, &mut subtypes);
    }
    subtypes.sort_unstable();
    subtypes.dedup();
    subtypes
}

fn for_each_characteristic_count(
    expression: &CharacteristicExpression,
    visit: &mut impl FnMut(CharacteristicCount),
) {
    match expression {
        CharacteristicExpression::Constant(_)
        | CharacteristicExpression::OtherBattlefieldSubtype(_)
        | CharacteristicExpression::StoredInteger { .. }
        | CharacteristicExpression::EntryLifePaid => {}
        CharacteristicExpression::Count(count) => visit(*count),
        CharacteristicExpression::Add(left, right)
        | CharacteristicExpression::Subtract(left, right) => {
            for_each_characteristic_count(left, visit);
            for_each_characteristic_count(right, visit);
        }
    }
}

fn collect_characteristic_subtypes<'a>(
    expression: &'a CharacteristicExpression,
    subtypes: &mut Vec<&'a str>,
) {
    match expression {
        CharacteristicExpression::OtherBattlefieldSubtype(subtype) => subtypes.push(subtype),
        CharacteristicExpression::Add(left, right)
        | CharacteristicExpression::Subtract(left, right) => {
            collect_characteristic_subtypes(left, subtypes);
            collect_characteristic_subtypes(right, subtypes);
        }
        CharacteristicExpression::Constant(_)
        | CharacteristicExpression::Count(_)
        | CharacteristicExpression::StoredInteger { .. }
        | CharacteristicExpression::EntryLifePaid => {}
    }
}

enum EitherSubtypeIter<'a> {
    Empty,
    One(Option<&'a str>),
    Named(std::slice::Iter<'a, String>),
    NamedPair(std::iter::Chain<std::slice::Iter<'a, String>, std::slice::Iter<'a, String>>),
    Basic(std::slice::Iter<'a, BasicLandType>),
    Many(std::vec::IntoIter<&'a str>),
}

impl<'a> Iterator for EitherSubtypeIter<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<Self::Item> {
        match self {
            Self::Empty => None,
            Self::One(value) => value.take(),
            Self::Named(values) => values.next().map(String::as_str),
            Self::NamedPair(values) => values.next().map(String::as_str),
            Self::Basic(values) => values.next().map(|value| value.oracle_name()),
            Self::Many(values) => values.next(),
        }
    }
}
