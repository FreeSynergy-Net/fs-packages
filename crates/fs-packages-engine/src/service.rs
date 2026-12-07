//! The whole path of one install: signed catalog, release file, signature, checksum, install with rollback.
//! Pattern: Facade over the traits of the core; downloading is a Strategy (`Fetch`) so tests need no network.

use std::fs;
use std::path::PathBuf;

use fs_packages_core::{
    CANCELLED, CancelToken, Format, InstallState, Progress, RunningCheck, SignaturePolicy,
    SignatureVerifier, UpdateError, Version,
};

/// Gets the bytes behind an address.
pub trait Fetch: Sync {
    /// # Errors
    /// Text describing why the address could not be read.
    fn get(&self, url: &str) -> Result<Vec<u8>, String>;

    /// Like [`Fetch::get`], and reports how far it is, and stops with [`CANCELLED`] when `cancel` is set. The default asks `cancel` once
    /// before and reports the whole size once after; a fetch that reads in pieces does it in between.
    ///
    /// # Errors
    /// Text describing why the address could not be read, or [`CANCELLED`].
    fn get_controlled(
        &self,
        url: &str,
        cancel: &CancelToken,
        progress: &(dyn Fn(Progress) + Sync),
    ) -> Result<Vec<u8>, String> {
        if cancel.is_cancelled() {
            return Err(CANCELLED.to_owned());
        }
        let bytes = self.get(url)?;
        let len = bytes.len() as u64;
        progress(Progress {
            done: len,
            total: Some(len),
        });
        Ok(bytes)
    }
}

/// Reads `file://` addresses and plain paths (local catalogs and draft releases).
#[derive(Debug, Default)]
pub struct FileFetch;

impl Fetch for FileFetch {
    fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        let path = url.strip_prefix("file://").unwrap_or(url);
        fs::read(path).map_err(|e| format!("{url}: {e}"))
    }
}

/// Why an install did not happen.
#[derive(Debug, PartialEq, Eq)]
pub enum InstallFailure {
    /// Fetching failed.
    Fetch(String),
    /// The catalog signature is not valid for the trusted key: nothing in the catalog is believed.
    CatalogSignature(String),
    /// The catalog text is unusable.
    Catalog(String),
    /// The catalog offers an older version than the installed one (replayed catalog).
    Downgrade,
    /// No such package offered.
    NotOffered,
    /// The format has no installer yet.
    Unsupported(Format),
    /// The offer is shown locked (a kind this store version does not install, or one that wants a newer store); the text is the reason.
    NotInstallable(String),
    /// Checksum differs from the catalog.
    Checksum,
    /// Signature of the release file is not valid for the trusted key.
    ReleaseSignature(String),
    /// The update step failed or was rolled back.
    Update(UpdateError),
    /// The person cancelled at a point where nothing was left half done: nothing on disk changed, or what was begun is gone again.
    Cancelled,
    /// Another process (the window, a command, the timer) is installing this package right now; nothing was changed here.
    Locked,
    /// The new version IS installed, but a background server of the program could not be ended (job step "end
    /// server"). Not an install failure: callers note the install, and tell the person this.
    ServerNotEnded {
        /// The version that was installed.
        version: Version,
        /// Why the server could not be ended.
        reason: String,
    },
}

/// Installs from a catalog that is already on disk or reachable through `Fetch`.
pub struct Installer<'a> {
    /// Where packages live.
    pub root: PathBuf,
    /// Signature check.
    pub verifier: &'a dyn SignatureVerifier,
    /// Downloads.
    pub fetch: &'a dyn Fetch,
    /// Running check.
    pub running: &'a dyn RunningCheck,
    /// Which format to prefer when a release has several (the store's own install mode, [`crate::preferred_format`]):
    /// `Rpm` or `Deb` for the package of this system, `Exe` on Windows (answered with `Unsupported`), else `TarGz`.
    pub prefer: Format,
    /// Who may sign; `SignaturePolicy::default()` trusts only the FreeSynergy release key.
    pub policy: SignaturePolicy,
}

/// The failure of an update step: a stop the person asked for is `Cancelled`, anything else `Update`.
pub(crate) fn failure_of(e: UpdateError) -> InstallFailure {
    match e {
        UpdateError::RolledBack(cause) if cause.0 == CANCELLED => InstallFailure::Cancelled,
        other => InstallFailure::Update(other),
    }
}

impl Installer<'_> {
    /// Verifies the catalog, then installs or updates `name`.
    ///
    /// # Errors
    /// `InstallFailure`; on every error before the update step nothing on disk was changed.
    pub fn install(
        &self,
        catalog: &[u8],
        catalog_sig: &[u8],
        name: &str,
        previous: Option<Version>,
    ) -> Result<Version, InstallFailure> {
        self.install_observed(catalog, catalog_sig, name, previous, &mut |_| {})
    }

    /// Like [`Installer::install`], and tells `observe` the stages passed: `Verified` once the catalog,
    /// checksum and release signature are good, `Installing` just before the update step. The end
    /// (`Installed`, or `Failed`) is the return value.
    ///
    /// # Errors
    /// `InstallFailure`, as for `install`.
    pub fn install_observed(
        &self,
        catalog: &[u8],
        catalog_sig: &[u8],
        name: &str,
        previous: Option<Version>,
        observe: &mut dyn FnMut(InstallState),
    ) -> Result<Version, InstallFailure> {
        let plan = self.plan(catalog, catalog_sig, name, previous)?;
        let downloaded = self.download(&plan)?;
        let prepared = self.check(&plan, downloaded)?;
        observe(InstallState::Verified);
        observe(InstallState::Installing);
        let mut done = self.commit_all(vec![prepared]);
        done.pop()
            .map_or(Err(InstallFailure::NotOffered), |(_, r)| r)
    }
}

/// With `FS_PACKAGES_TIMING=1` the time of each step goes to stderr, to find out where a slow install spends it.
pub(crate) fn timing(step: &str, what: &str, since: std::time::Instant) {
    if std::env::var_os("FS_PACKAGES_TIMING").is_some() {
        eprintln!(
            "timing {step:<9} {:>7.2}s  {what}",
            since.elapsed().as_secs_f64()
        );
    }
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

impl std::fmt::Display for InstallFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Fetch(what) => write!(f, "could not download: {what}"),
            Self::CatalogSignature(why) => write!(
                f,
                "the catalog is not signed by a trusted key; nothing in it is believed ({why})"
            ),
            Self::Catalog(what) => write!(f, "the catalog is not usable: {what}"),
            Self::Downgrade => {
                f.write_str("the catalog offers an older version than the installed one (refused)")
            }
            Self::NotOffered => f.write_str("not offered by this source"),
            Self::NotInstallable(why) => {
                write!(f, "this store version does not install it: {why}")
            }
            Self::Unsupported(Format::Exe) => f.write_str(
                "Unsupported: the Windows setup.exe cannot be installed by the store yet (the store itself does not run on Windows)",
            ),
            Self::Unsupported(format) => write!(f, "no installer for the format {format:?} yet"),
            Self::Checksum => {
                f.write_str("the downloaded file does not match the checksum in the catalog")
            }
            Self::ReleaseSignature(why) => {
                write!(f, "the downloaded file is not signed by a trusted key ({why})")
            }
            Self::Cancelled => f.write_str("cancelled; nothing was changed"),
            Self::Locked => f.write_str("another store process is installing it right now; nothing was changed"),
            Self::Update(UpdateError::RolledBack(cause)) => {
                write!(f, "installing failed and was rolled back: {}", cause.0)
            }
            Self::Update(e) => write!(f, "installing failed: {e:?}"),
            Self::ServerNotEnded { version, reason } => write!(
                f,
                "{version} is installed, but the old background server could not be ended: {reason}. End it by hand so that the new version starts"
            ),
        }
    }
}
