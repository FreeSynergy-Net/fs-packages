//! The first half of an install: plan from the signed catalog, download, check. Nothing on the machine changes.
//! Pattern: Unit of Work in two steps (prepare, then commit in `batch.rs`); the download is the only part that
//! waits for the network, so a batch runs it for all packages at once.

use fs_packages_catalog::{CatalogEntry, parse_catalog};
use fs_packages_core::{
    CANCELLED, CancelToken, Format, Package, Progress, SignatureOutcome, SourceId, VerifiedPackage,
    Version,
};
use sha2::{Digest, Sha256};

use crate::service::{InstallFailure, Installer, hex, timing};

/// What to fetch for one package, decided from the verified catalog.
#[derive(Debug)]
pub struct Plan {
    entry: CatalogEntry,
    previous: Option<Version>,
    format: Format,
    /// (location, signature address, sha256) of each file.
    wanted: Vec<(String, String, String)>,
}

impl Plan {
    /// The name of the package.
    #[must_use]
    pub fn name(&self) -> &str {
        self.entry.name.as_str()
    }

    /// The format that will be installed: the package of this system, or the `tar.gz`.
    #[must_use]
    pub fn format(&self) -> Format {
        self.format
    }

    /// The download addresses of the files that will be fetched.
    #[must_use]
    pub fn locations(&self) -> Vec<&str> {
        self.wanted.iter().map(|(l, _, _)| l.as_str()).collect()
    }
}

/// Downloaded files with their signatures, not checked yet.
#[derive(Debug)]
pub struct Downloaded(Vec<(Vec<u8>, Vec<u8>)>, CancelToken);

/// A package that passed every check and waits to be installed.
#[derive(Debug)]
pub struct Prepared {
    pub(crate) verified: VerifiedPackage,
    pub(crate) previous: Option<Version>,
    pub(crate) files: Vec<Vec<u8>>,
    pub(crate) signer: String,
    pub(crate) cancel: CancelToken,
}

impl Prepared {
    /// The name of the package.
    #[must_use]
    pub fn name(&self) -> &str {
        self.verified.package().name.as_str()
    }

    /// The same package with another cancel token: what the person's "Cancel" sets (the install looks at it between its small steps).
    #[must_use]
    pub fn with_cancel(mut self, cancel: CancelToken) -> Self {
        self.cancel = cancel;
        self
    }

    /// Fingerprint (upper-case hex) of the key that signed the release file.
    #[must_use]
    pub fn signer(&self) -> &str {
        &self.signer
    }

    /// The version that will be installed.
    #[must_use]
    pub fn version(&self) -> Version {
        self.verified.package().version
    }
}

impl Installer<'_> {
    /// Verifies the catalog and decides which files `name` needs.
    ///
    /// # Errors
    /// `InstallFailure` before anything was downloaded.
    pub fn plan(
        &self,
        catalog: &[u8],
        catalog_sig: &[u8],
        name: &str,
        previous: Option<Version>,
    ) -> Result<Plan, InstallFailure> {
        let outcome = self.verifier.verify(catalog, Some(catalog_sig));
        if !self.policy.is_satisfied_by(&outcome) {
            // Whatever is not a valid signature of a trusted key, new kinds included, is refused; the text says which.
            return Err(InstallFailure::CatalogSignature(format!("{outcome:?}")));
        }
        let text =
            std::str::from_utf8(catalog).map_err(|e| InstallFailure::Catalog(e.to_string()))?;
        let parsed = parse_catalog(text).map_err(|e| InstallFailure::Catalog(e.0))?;
        let entry = parsed
            .entries
            .into_iter()
            .find(|e| e.name.as_str() == name)
            .ok_or(InstallFailure::NotOffered)?;
        if let Some(reason) = &entry.locked {
            return Err(InstallFailure::NotInstallable(reason.clone()));
        }
        // A Windows store is offered the setup.exe; there is no installer for it, and that is said, not hidden.
        if self.prefer == Format::Exe {
            return Err(InstallFailure::Unsupported(Format::Exe));
        }
        if !matches!(entry.format, Format::TarGz | Format::Rpm | Format::Deb) {
            return Err(InstallFailure::Unsupported(entry.format));
        }
        // A main file that is a deb is for apt only; handing it to a store of another kind would run the wrong tool.
        if entry.format == Format::Deb && self.prefer != Format::Deb {
            return Err(InstallFailure::Unsupported(Format::Deb));
        }
        if previous.is_some_and(|p| entry.version < p) {
            return Err(InstallFailure::Downgrade);
        }
        // The package of this system when the store itself came that way and the release has such files
        // (rpm on Fedora, deb on Debian and Ubuntu); else the main file, normally the `tar.gz`.
        let native = match self.prefer {
            Format::Rpm => Some((Format::Rpm, &entry.rpms)),
            Format::Deb => Some((Format::Deb, &entry.debs)),
            _ => None,
        }
        .filter(|(_, files)| !files.is_empty());
        let (format, wanted) = if let Some((format, files)) = native {
            let all = files.iter().map(|r| {
                (
                    r.location.clone(),
                    r.signature_url.clone(),
                    r.sha256.clone(),
                )
            });
            (format, all.collect())
        } else {
            (
                entry.format,
                vec![(
                    entry.location.clone(),
                    entry.signature_url.clone(),
                    entry.sha256.clone(),
                )],
            )
        };
        Ok(Plan {
            entry,
            previous,
            format,
            wanted,
        })
    }

    /// Downloads the files of the plan.
    ///
    /// # Errors
    /// `Fetch` when an address cannot be read.
    pub fn download(&self, plan: &Plan) -> Result<Downloaded, InstallFailure> {
        self.download_controlled(plan, &CancelToken::new(), &|_| {})
    }

    /// Like [`Installer::download`], with a way to stop (`cancel`: nothing is on the machine yet, so stopping is always safe) and a report
    /// of how far the release files are (`progress`, called while a file is read; the signature files are small and not reported).
    ///
    /// # Errors
    /// `Cancelled` when `cancel` was set; else as `download`.
    pub fn download_controlled(
        &self,
        plan: &Plan,
        cancel: &CancelToken,
        progress: &(dyn Fn(Progress) + Sync),
    ) -> Result<Downloaded, InstallFailure> {
        let mut all = Vec::new();
        for (location, signature_url, _) in &plan.wanted {
            let t = std::time::Instant::now();
            let file = self
                .fetch
                .get_controlled(location, cancel, progress)
                .map_err(fetch_failure)?;
            let sig = self
                .fetch
                .get_controlled(signature_url, cancel, &|_| {})
                .map_err(fetch_failure)?;
            timing("download", location, t);
            all.push((file, sig));
        }
        Ok(Downloaded(all, cancel.clone()))
    }

    /// Checks sums and signatures of what was downloaded.
    ///
    /// # Errors
    /// `Checksum` or `ReleaseSignature`.
    pub fn check(&self, plan: &Plan, downloaded: Downloaded) -> Result<Prepared, InstallFailure> {
        let cancel = downloaded.1;
        let mut files = Vec::new();
        let mut outcome = SignatureOutcome::Missing;
        for ((location, _, sha256), (file, sig)) in plan.wanted.iter().zip(downloaded.0) {
            if cancel.is_cancelled() {
                return Err(InstallFailure::Cancelled);
            }
            let t = std::time::Instant::now();
            if hex(&Sha256::digest(&file)) != sha256.to_ascii_lowercase() {
                return Err(InstallFailure::Checksum);
            }
            timing("sha256", location, t);
            let t = std::time::Instant::now();
            outcome = self.verifier.verify(&file, Some(&sig));
            timing("signature", location, t);
            if !self.policy.is_satisfied_by(&outcome) {
                return Err(InstallFailure::ReleaseSignature(format!("{outcome:?}")));
            }
            files.push(file);
        }
        let signer = match &outcome {
            SignatureOutcome::Valid { fingerprint } => fingerprint.to_ascii_uppercase(),
            _ => String::new(),
        };
        let package = Package {
            name: plan.entry.name.clone(),
            kind: plan.entry.kind,
            version: plan.entry.version,
            format: plan.format,
            source: SourceId("catalog".to_owned()),
        };
        let verified = VerifiedPackage::checked(&self.policy, outcome, package)
            .map_err(|o| InstallFailure::ReleaseSignature(format!("{o:?}")))?;
        Ok(Prepared {
            verified,
            previous: plan.previous,
            files,
            signer,
            cancel,
        })
    }
}

/// A fetch that stopped because the person asked is `Cancelled`; anything else is a download problem.
fn fetch_failure(text: String) -> InstallFailure {
    if text == CANCELLED {
        InstallFailure::Cancelled
    } else {
        InstallFailure::Fetch(text)
    }
}
