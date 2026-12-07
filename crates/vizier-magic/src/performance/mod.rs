#[cfg(feature = "allocation-profiling")]
pub mod allocation;
mod c4;
mod fixture;
mod l200;
mod l200_conditions;
mod o2;
mod p32;
mod payment_tap;
mod replay;
#[cfg(test)]
mod static_sources_tests;
mod stats;
mod t500;
mod u100;
mod x_combat;
mod x_ir;
mod x_proposals;

use std::path::PathBuf;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};
use std::{fmt::Write as _, io};

use serde::Serialize;
use sha2::{Digest, Sha256};

pub use c4::CommanderReport;
pub use l200::LayeredCharacteristicsReport;
pub use o2::OrdinaryTwoPlayerReport;
pub use p32::PaymentSearchReport;
pub use payment_tap::PaymentTapReport;
pub use t500::MassTokenReport;
pub use u100::MassUntapReport;
pub use x_ir::CustomIrReport;
pub use x_proposals::AdversarialProposalReport;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkloadSelection {
    All,
    OrdinaryTwoPlayer,
    MassUntap,
    LayeredCharacteristics,
    ConditionalCharacteristics,
    MassTokens,
    Commander,
    PaymentSearch,
    PaymentTap,
    AdversarialProposals,
}

#[derive(Debug, Clone)]
pub struct PerformanceConfig {
    pub replay_samples: usize,
    pub query_samples: usize,
    pub enforce_budgets: bool,
    pub measurement_only: bool,
    pub allocation_only: bool,
    pub workload: WorkloadSelection,
    pub payment_cardpack: Option<PathBuf>,
}

impl Default for PerformanceConfig {
    fn default() -> Self {
        Self {
            replay_samples: 7,
            query_samples: 25,
            enforce_budgets: false,
            measurement_only: false,
            allocation_only: false,
            workload: WorkloadSelection::All,
            payment_cardpack: None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CliOptions {
    pub config: PerformanceConfig,
    pub output: Option<PathBuf>,
}

impl CliOptions {
    /// Parses the standalone profiling harness options.
    ///
    /// # Errors
    ///
    /// Returns an error for an unknown option, missing value, or zero sample
    /// count.
    pub fn parse(arguments: impl IntoIterator<Item = String>) -> Result<Self, PerformanceError> {
        let mut options = Self {
            config: PerformanceConfig::default(),
            output: None,
        };
        let mut arguments = arguments.into_iter();
        while let Some(argument) = arguments.next() {
            match argument.as_str() {
                "--quick" => {
                    options.config.replay_samples = 3;
                    options.config.query_samples = 7;
                }
                "--replay-samples" => {
                    options.config.replay_samples = parse_count(arguments.next(), &argument)?;
                }
                "--query-samples" => {
                    options.config.query_samples = parse_count(arguments.next(), &argument)?;
                }
                "--output" => {
                    options.output = Some(PathBuf::from(arguments.next().ok_or_else(|| {
                        PerformanceError::Argument("--output needs a path".into())
                    })?));
                }
                "--payment-cardpack" => {
                    options.config.payment_cardpack =
                        Some(PathBuf::from(arguments.next().ok_or_else(|| {
                            PerformanceError::Argument("--payment-cardpack needs a path".into())
                        })?));
                }
                "--enforce-budgets" => options.config.enforce_budgets = true,
                "--measurement-only" => options.config.measurement_only = true,
                "--allocation-only" => options.config.allocation_only = true,
                "--workload" => {
                    options.config.workload = match arguments.next().as_deref() {
                        Some("all") => WorkloadSelection::All,
                        Some("o2") => WorkloadSelection::OrdinaryTwoPlayer,
                        Some("u100") => WorkloadSelection::MassUntap,
                        Some("l200") => WorkloadSelection::LayeredCharacteristics,
                        Some("l200-conditions") => WorkloadSelection::ConditionalCharacteristics,
                        Some("t500") => WorkloadSelection::MassTokens,
                        Some("c4") => WorkloadSelection::Commander,
                        Some("p32") => WorkloadSelection::PaymentSearch,
                        Some("ptap") => WorkloadSelection::PaymentTap,
                        Some("x") => WorkloadSelection::AdversarialProposals,
                        Some(value) => {
                            return Err(PerformanceError::Argument(format!(
                                "unknown runtime_perf workload: {value}"
                            )));
                        }
                        None => {
                            return Err(PerformanceError::Argument(
                                "--workload needs all, o2, u100, l200, l200-conditions, t500, p32, ptap, c4, or x"
                                    .into(),
                            ));
                        }
                    };
                }
                _ => {
                    return Err(PerformanceError::Argument(format!(
                        "unknown runtime_perf option: {argument}"
                    )));
                }
            }
        }
        if options.config.payment_cardpack.is_some()
            && !matches!(
                options.config.workload,
                WorkloadSelection::All | WorkloadSelection::PaymentSearch
            )
        {
            return Err(PerformanceError::Argument(
                "--payment-cardpack requires workload p32 or all".into(),
            ));
        }
        Ok(options)
    }
}

fn parse_count(value: Option<String>, option: &str) -> Result<usize, PerformanceError> {
    let value =
        value.ok_or_else(|| PerformanceError::Argument(format!("{option} needs a value")))?;
    let count = value
        .parse::<usize>()
        .map_err(|_| PerformanceError::Argument(format!("{option} needs a positive integer")))?;
    if count == 0 {
        return Err(PerformanceError::Argument(format!(
            "{option} needs a positive integer"
        )));
    }
    Ok(count)
}

#[derive(Debug, Serialize)]
pub struct RuntimePerformanceReport {
    schema: u32,
    generated_unix_millis: u128,
    source: SourceMetadata,
    artifact: ArtifactMetadata,
    machine: MachineMetadata,
    unsupported_measurements: [UnsupportedMeasurement; 2],
    workloads: WorkloadReports,
    #[cfg(feature = "allocation-profiling")]
    #[serde(skip_serializing_if = "Option::is_none")]
    allocations: Option<AllocationReports>,
}

#[derive(Debug, Serialize)]
struct UnsupportedMeasurement {
    measurement: &'static str,
    reason: &'static str,
}

fn unsupported_measurements() -> [UnsupportedMeasurement; 2] {
    [
        UnsupportedMeasurement {
            measurement: "projected_command_delta_bytes",
            reason: "the native game-core boundary does not encode the viewer delta owned by the connection actor",
        },
        UnsupportedMeasurement {
            measurement: "durable_acknowledgment_latency",
            reason: "the local runtime harness has no provisioned durable host and ends at core output",
        },
    ]
}

#[derive(Debug, Serialize)]
struct SourceMetadata {
    revision: String,
    dirty: bool,
}

#[derive(Debug, Serialize)]
struct ArtifactMetadata {
    executable: String,
    executable_sha256: String,
    profile: &'static str,
    instrumentation: &'static str,
}

#[derive(Debug, Serialize)]
struct MachineMetadata {
    rustc: String,
    operating_system: String,
    load: String,
}

#[derive(Debug, Serialize)]
struct WorkloadReports {
    #[serde(skip_serializing_if = "Option::is_none")]
    ordinary_two_player: Option<OrdinaryTwoPlayerReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mass_untap: Option<Vec<MassUntapReport>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    layered_characteristics: Option<LayeredCharacteristicsReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    conditional_characteristics: Option<Vec<l200_conditions::ConditionalCharacteristicsReport>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mass_tokens: Option<MassTokenReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    commander: Option<CommanderReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    payment_search: Option<PaymentSearchReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    payment_tap: Option<PaymentTapReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    adversarial_proposals: Option<Vec<AdversarialProposalReport>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    custom_ir: Option<CustomIrReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    combat: Option<x_combat::CombatReport>,
}

#[cfg(feature = "allocation-profiling")]
#[derive(Debug, Serialize)]
struct AllocationReports {
    #[serde(skip_serializing_if = "Option::is_none")]
    ordinary_two_player: Option<o2::OrdinaryTwoPlayerAllocationReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mass_untap: Option<Vec<u100::MassUntapAllocationReport>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    layered_characteristics: Option<l200::LayeredCharacteristicsAllocationReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    conditional_characteristics:
        Option<Vec<l200_conditions::ConditionalCharacteristicsAllocationReport>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    mass_tokens: Option<t500::MassTokenAllocationReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    commander: Option<c4::CommanderAllocationReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    payment_search: Option<p32::PaymentSearchAllocationReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    payment_tap: Option<payment_tap::PaymentTapAllocationReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    adversarial_proposals: Option<Vec<x_proposals::AdversarialProposalAllocationReport>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    custom_ir: Option<x_ir::CustomIrAllocationReport>,
    #[serde(skip_serializing_if = "Option::is_none")]
    combat: Option<x_combat::CombatAllocationReport>,
}

/// Executes the deterministic runtime performance workload matrix.
///
/// # Errors
///
/// Returns an error when fixture construction, execution, replay, or metadata
/// collection fails.
pub fn run(config: &PerformanceConfig) -> Result<RuntimePerformanceReport, PerformanceError> {
    let generated_unix_millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|error| PerformanceError::Workload(error.to_string()))?
        .as_millis();
    #[cfg(not(feature = "allocation-profiling"))]
    if config.allocation_only {
        return Err(PerformanceError::Argument(
            "--allocation-only requires the allocation-profiling feature".into(),
        ));
    }
    #[cfg(feature = "allocation-profiling")]
    let allocations = config
        .allocation_only
        .then(|| measure_allocations(config))
        .transpose()?;
    let ordinary_two_player = (!config.allocation_only
        && matches!(
            config.workload,
            WorkloadSelection::All | WorkloadSelection::OrdinaryTwoPlayer
        ))
    .then(|| o2::run(config))
    .transpose()?;
    let mass_untap = (!config.allocation_only
        && matches!(
            config.workload,
            WorkloadSelection::All | WorkloadSelection::MassUntap
        ))
    .then(|| u100::run(config))
    .transpose()?;
    let layered_characteristics = (!config.allocation_only
        && matches!(
            config.workload,
            WorkloadSelection::All | WorkloadSelection::LayeredCharacteristics
        ))
    .then(|| l200::run(config))
    .transpose()?;
    let conditional_characteristics = (!config.allocation_only
        && matches!(
            config.workload,
            WorkloadSelection::All | WorkloadSelection::ConditionalCharacteristics
        ))
    .then(|| l200_conditions::run(config))
    .transpose()?;
    let mass_tokens = (!config.allocation_only
        && matches!(
            config.workload,
            WorkloadSelection::All | WorkloadSelection::MassTokens
        ))
    .then(|| t500::run(config))
    .transpose()?;
    let commander = (!config.allocation_only
        && matches!(
            config.workload,
            WorkloadSelection::All | WorkloadSelection::Commander
        ))
    .then(|| c4::run(config))
    .transpose()?;
    let payment_search = (!config.allocation_only
        && matches!(
            config.workload,
            WorkloadSelection::All | WorkloadSelection::PaymentSearch
        ))
    .then(|| p32::run(config))
    .transpose()?;
    let payment_tap = (!config.allocation_only
        && matches!(
            config.workload,
            WorkloadSelection::All | WorkloadSelection::PaymentTap
        ))
    .then(|| payment_tap::run(config))
    .transpose()?;
    let adversarial_proposals = (!config.allocation_only
        && matches!(
            config.workload,
            WorkloadSelection::All | WorkloadSelection::AdversarialProposals
        ))
    .then(|| x_proposals::run(config))
    .transpose()?;
    let custom_ir = (!config.allocation_only
        && matches!(
            config.workload,
            WorkloadSelection::All | WorkloadSelection::AdversarialProposals
        ))
    .then(|| x_ir::run(config))
    .transpose()?;
    let combat = (!config.allocation_only
        && matches!(
            config.workload,
            WorkloadSelection::All | WorkloadSelection::AdversarialProposals
        ))
    .then(|| x_combat::run(config))
    .transpose()?;
    if config.enforce_budgets
        && let Some(ordinary_two_player) = &ordinary_two_player
    {
        ordinary_two_player.validate_budgets()?;
    }
    let (source, artifact, machine) = if config.measurement_only {
        measurement_metadata()
    } else {
        host_metadata()?
    };
    Ok(RuntimePerformanceReport {
        schema: 1,
        generated_unix_millis,
        source,
        artifact,
        machine,
        unsupported_measurements: unsupported_measurements(),
        workloads: WorkloadReports {
            ordinary_two_player,
            mass_untap,
            layered_characteristics,
            conditional_characteristics,
            mass_tokens,
            commander,
            payment_search,
            payment_tap,
            adversarial_proposals,
            custom_ir,
            combat,
        },
        #[cfg(feature = "allocation-profiling")]
        allocations,
    })
}

#[cfg(feature = "allocation-profiling")]
fn measure_allocations(config: &PerformanceConfig) -> Result<AllocationReports, PerformanceError> {
    let ordinary_two_player = matches!(
        config.workload,
        WorkloadSelection::All | WorkloadSelection::OrdinaryTwoPlayer
    )
    .then(|| o2::measure_allocations(config.enforce_budgets))
    .transpose()?;
    let mass_untap = matches!(
        config.workload,
        WorkloadSelection::All | WorkloadSelection::MassUntap
    )
    .then(|| u100::measure_allocations(config.enforce_budgets))
    .transpose()?;
    let layered_characteristics = matches!(
        config.workload,
        WorkloadSelection::All | WorkloadSelection::LayeredCharacteristics
    )
    .then(|| l200::measure_allocations(config.enforce_budgets))
    .transpose()?;
    let conditional_characteristics = matches!(
        config.workload,
        WorkloadSelection::All | WorkloadSelection::ConditionalCharacteristics
    )
    .then(|| l200_conditions::measure_allocations(config.enforce_budgets))
    .transpose()?;
    let mass_tokens = matches!(
        config.workload,
        WorkloadSelection::All | WorkloadSelection::MassTokens
    )
    .then(|| t500::measure_allocations(config.enforce_budgets))
    .transpose()?;
    let commander = matches!(
        config.workload,
        WorkloadSelection::All | WorkloadSelection::Commander
    )
    .then(|| c4::measure_allocations(config.enforce_budgets))
    .transpose()?;
    let payment_search = matches!(
        config.workload,
        WorkloadSelection::All | WorkloadSelection::PaymentSearch
    )
    .then(|| p32::measure_allocations(config))
    .transpose()?;
    let payment_tap = matches!(
        config.workload,
        WorkloadSelection::All | WorkloadSelection::PaymentTap
    )
    .then(|| payment_tap::measure_allocations(config.enforce_budgets))
    .transpose()?;
    let adversarial_proposals = matches!(
        config.workload,
        WorkloadSelection::All | WorkloadSelection::AdversarialProposals
    )
    .then(|| x_proposals::measure_allocations(config.enforce_budgets))
    .transpose()?;
    let custom_ir = matches!(
        config.workload,
        WorkloadSelection::All | WorkloadSelection::AdversarialProposals
    )
    .then(|| x_ir::measure_allocations(config.enforce_budgets))
    .transpose()?;
    let combat = matches!(
        config.workload,
        WorkloadSelection::All | WorkloadSelection::AdversarialProposals
    )
    .then(|| x_combat::measure_allocations(config.enforce_budgets))
    .transpose()?;
    Ok(AllocationReports {
        ordinary_two_player,
        mass_untap,
        layered_characteristics,
        conditional_characteristics,
        mass_tokens,
        commander,
        payment_search,
        payment_tap,
        adversarial_proposals,
        custom_ir,
        combat,
    })
}

fn measurement_metadata() -> (SourceMetadata, ArtifactMetadata, MachineMetadata) {
    (
        SourceMetadata {
            revision: String::new(),
            dirty: false,
        },
        ArtifactMetadata {
            executable: String::new(),
            executable_sha256: String::new(),
            profile: if cfg!(debug_assertions) {
                "debug"
            } else {
                "release"
            },
            instrumentation: if cfg!(feature = "allocation-profiling") {
                "runtime-profiling+allocation-profiling"
            } else if cfg!(feature = "runtime-profiling") {
                "runtime-profiling"
            } else {
                "none"
            },
        },
        MachineMetadata {
            rustc: String::new(),
            operating_system: String::new(),
            load: String::new(),
        },
    )
}

fn host_metadata() -> Result<(SourceMetadata, ArtifactMetadata, MachineMetadata), PerformanceError>
{
    let executable = std::env::current_exe().map_err(PerformanceError::Io)?;
    let executable_bytes = std::fs::read(&executable).map_err(PerformanceError::Io)?;
    let source_status = command_output("git", &["status", "--porcelain"]);
    Ok((
        SourceMetadata {
            revision: command_output("git", &["rev-parse", "HEAD"]),
            dirty: !source_status.is_empty(),
        },
        ArtifactMetadata {
            executable: executable.display().to_string(),
            executable_sha256: sha256_hex(&executable_bytes),
            profile: if cfg!(debug_assertions) {
                "debug"
            } else {
                "release"
            },
            instrumentation: if cfg!(feature = "allocation-profiling") {
                "runtime-profiling+allocation-profiling"
            } else if cfg!(feature = "runtime-profiling") {
                "runtime-profiling"
            } else {
                "none"
            },
        },
        MachineMetadata {
            rustc: command_output("rustc", &["--version", "--verbose"]),
            operating_system: command_output("uname", &["-a"]),
            load: command_output("uptime", &[]),
        },
    ))
}

fn command_output(program: &str, arguments: &[&str]) -> String {
    Command::new(program)
        .args(arguments)
        .output()
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        .unwrap_or_default()
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(64);
    for byte in Sha256::digest(bytes) {
        write!(&mut output, "{byte:02x}").expect("writing to a String cannot fail");
    }
    output
}

#[derive(Debug)]
pub enum PerformanceError {
    Argument(String),
    Io(io::Error),
    Workload(String),
}

impl std::fmt::Display for PerformanceError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Argument(error) | Self::Workload(error) => formatter.write_str(error),
            Self::Io(error) => error.fmt(formatter),
        }
    }
}

impl std::error::Error for PerformanceError {}

fn workload_error(error: impl Into<String>) -> PerformanceError {
    PerformanceError::Workload(error.into())
}

const fn diagnostic_counts_enabled() -> bool {
    cfg!(any(test, feature = "runtime-profiling"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_cli_profile_is_bounded() {
        let options = CliOptions::parse(["--quick".to_owned()]).expect("quick options");
        assert_eq!(options.config.replay_samples, 3);
        assert_eq!(options.config.query_samples, 7);
    }

    #[test]
    fn cli_selects_one_workload() {
        let options = CliOptions::parse([
            "--workload".to_owned(),
            "u100".to_owned(),
            "--query-samples".to_owned(),
            "3".to_owned(),
        ])
        .expect("workload options");
        assert_eq!(options.config.workload, WorkloadSelection::MassUntap);
        assert_eq!(options.config.query_samples, 3);
    }

    #[test]
    fn cli_selects_allocation_measurement() {
        let options = CliOptions::parse([
            "--allocation-only".to_owned(),
            "--workload".to_owned(),
            "o2".to_owned(),
        ])
        .expect("allocation options");
        assert!(options.config.allocation_only);
        assert_eq!(
            options.config.workload,
            WorkloadSelection::OrdinaryTwoPlayer
        );
    }

    #[test]
    fn cli_scopes_candidate_cardpacks_to_payment_workloads() {
        let options = CliOptions::parse(
            [
                "--workload",
                "p32",
                "--payment-cardpack",
                "target/candidate.vzc",
            ]
            .map(str::to_owned),
        )
        .expect("candidate payment options");
        assert_eq!(
            options.config.payment_cardpack,
            Some(PathBuf::from("target/candidate.vzc"))
        );
        for args in [
            vec!["--payment-cardpack"],
            vec![
                "--workload",
                "o2",
                "--payment-cardpack",
                "target/candidate.vzc",
            ],
        ] {
            assert!(CliOptions::parse(args.into_iter().map(str::to_owned)).is_err());
        }
    }

    #[test]
    fn cli_rejects_zero_samples() {
        let error = CliOptions::parse(["--query-samples".to_owned(), "0".to_owned()])
            .expect_err("zero samples");
        assert!(matches!(
            error,
            PerformanceError::Argument(message)
                if message == "--query-samples needs a positive integer"
        ));
    }
}
