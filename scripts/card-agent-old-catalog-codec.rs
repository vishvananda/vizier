// OFFLINE ONLY: appended to artifact.rs in a disposable diagnostic tree.
// Raw sections are not cardpack artifacts and carry no coverage/publication proof.
impl LoadedCardPack {
    pub fn offline_catalog_sections(catalog: &DefinitionCatalog, rules: &Ruleset)
        -> Result<(Vec<u8>, Vec<u8>), ArtifactError> {
        Ok((catalog::encode(catalog)?, ruleset::encode(rules)?))
    }

    pub fn offline_load_sections(catalog_bytes: &[u8], rules_bytes: &[u8])
        -> Result<(DefinitionCatalog, Ruleset), ArtifactError> {
        let catalog = catalog::decode(catalog_bytes)?;
        let rules = ruleset::decode(rules_bytes)?;
        assert_eq!(catalog::encode(&catalog)?, catalog_bytes, "canonical diagnostic catalog");
        assert_eq!(ruleset::encode(&rules)?, rules_bytes, "canonical diagnostic rules");
        Ok((catalog, rules))
    }
}
