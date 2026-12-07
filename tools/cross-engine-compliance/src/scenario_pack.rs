//! The cross-engine adapters share Vizier's admitted Oracle Grammar cardpack.

use std::{fs::File, io::Read};

use vizier_compliance::{ComplianceError, SUPPORTED_ORACLE_PACK};
use vizier_magic::CardPack;

pub(super) fn load() -> Result<CardPack, ComplianceError> {
    if let Some(path) = std::env::var_os("VIZIER_COMPLIANCE_PREPARED_BASE") {
        let mut bytes = Vec::new();
        File::open(path)
            .and_then(|file| {
                file.take(SUPPORTED_ORACLE_PACK.len() as u64 + 1)
                    .read_to_end(&mut bytes)
            })
            .map_err(|error| ComplianceError::io("read the prepared Oracle cardpack", error))?;
        if bytes != SUPPORTED_ORACLE_PACK {
            return Err(ComplianceError::invalid(
                "prepared cardpack differs from the adapter's published Oracle cardpack",
            ));
        }
    }
    CardPack::from_artifact(SUPPORTED_ORACLE_PACK).map_err(|error| {
        ComplianceError::fault(format!("admit the published Oracle cardpack: {error}"))
    })
}
