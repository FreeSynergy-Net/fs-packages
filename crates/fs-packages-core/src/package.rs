//! Pattern: Value object. Name and version come from the contract `fs-kernel-catalogs`.
//! What can be installed: a program, frontend, component or theme, in one of several formats.

use fs_kernel_catalogs::software::{PackageName, Version};

/// What kind of thing a package is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A program (engine).
    Program,
    /// A frontend for a program.
    Frontend,
    /// A component.
    Component,
    /// A theme.
    Theme,
    /// A server (a background service): the catalog may list it, this store version does not install it yet (shown locked, "Coming soon").
    Server,
    /// An icon theme: listed, not installable yet (shown locked, "Coming soon").
    IconTheme,
    /// A kind written in the catalog that this store version does not know. The entry is shown locked ("not supported by this version of the
    /// store") with what could be read; it is never an error for the entry, the other packages or the catalog.
    Unsupported,
}

impl Kind {
    /// Can this store version install a package of this kind?
    #[must_use]
    pub fn is_installable(self) -> bool {
        matches!(
            self,
            Kind::Program | Kind::Frontend | Kind::Component | Kind::Theme
        )
    }
}

/// How the package is delivered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// rpm, installed through dnf.
    Rpm,
    /// Flatpak.
    Flatpak,
    /// AppImage.
    AppImage,
    /// tar.gz archive.
    TarGz,
    /// deb, installed through apt (Debian, Ubuntu).
    Deb,
    /// Windows `-setup.exe`. Offered on Windows; the store has no installer for it yet (`Unsupported`).
    Exe,
}

/// One installable package as offered by a source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    /// Name.
    pub name: PackageName,
    /// Kind.
    pub kind: Kind,
    /// Version.
    pub version: Version,
    /// Delivery format.
    pub format: Format,
    /// Id of the source it came from.
    pub source: fs_kernel_catalogs::SourceId,
}
