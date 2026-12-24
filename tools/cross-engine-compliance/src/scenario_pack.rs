//! The cross-engine adapters share Vizier's admitted Oracle Grammar cardpack.

use vizier_compliance::ComplianceError;
use vizier_content_magic::content_parts::{pack_identity, supported_playtest_pack};
use vizier_magic::CardPack;

pub(super) fn load() -> Result<CardPack, ComplianceError> {
    let published = supported_playtest_pack();
    if let Some(prepared) = std::env::var_os("VIZIER_COMPLIANCE_PREPARED_BASE") {
        let identity = |path: &std::path::Path| {
            pack_identity(path).map_err(|error| {
                ComplianceError::invalid(format!("read the prepared Oracle cardpack: {error}"))
            })
        };
        if identity(prepared.as_ref())? != identity(&published)? {
            return Err(ComplianceError::invalid(
                "prepared cardpack differs from the adapter's published Oracle cardpack",
            ));
        }
    }
    CardPack::load(&published, None).map_err(|error| {
        ComplianceError::fault(format!("admit the published Oracle cardpack: {error}"))
    })
}
