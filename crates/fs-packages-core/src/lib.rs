//! Core of the FreeSynergy launcher: traits and small value types, no input or output.
//! See `DESIGN.md` for the pattern map.
#![deny(missing_docs)]

pub mod capability;
pub mod control;
pub mod details;
pub mod language;
pub mod names;
pub mod package;
pub mod progress_words;
pub mod signature;
pub mod source;
pub mod state;
pub mod strategy;
pub mod update;
pub mod words;

pub use capability::{Capability, Provider, Resolution, resolve};
pub use control::{CANCELLED, CancelToken, Progress};
pub use details::{
    Description, Details, Feature, Origin, ReleaseNote, Screenshot, TrustLevel, WikiRef,
};
pub use fs_kernel_catalogs::software::{PackageName, Pre, Stage, Version};
pub use fs_kernel_catalogs::{Source, SourceId};
pub use fs_lib_signature::{
    SignatureOutcome, SignaturePolicy, SignatureVerifier, TRUSTED_FINGERPRINT,
};
pub use names::display_name;
pub use package::{Format, Kind, Package};
pub use signature::VerifiedPackage;
pub use source::{REFERENCE_ID, REFERENCE_URL, SourceError, SourceRepository, reference_source};
pub use state::{Event, InstallState, TransitionError};
pub use strategy::{InstallError, InstallStrategy};
pub use update::{RunningCheck, Update, UpdateError, run_update};
