//! Pattern: Capability object (`VerifiedPackage`) – holding it is the right to install.
//! The signature types and the trust rule come from `fs-lib-signature`; this module only adds the gate:
//! without a valid signature from a trusted key there is no `VerifiedPackage`, so nothing to install.

use fs_lib_signature::{SignatureOutcome, SignaturePolicy};

use crate::package::Package;

/// A package whose signature passed the policy. [`VerifiedPackage::checked`] is the only way to get one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedPackage(Package);

impl VerifiedPackage {
    /// Hands out the right to install when `outcome` satisfies `policy`.
    ///
    /// # Errors
    /// The outcome itself when it does not satisfy the policy.
    pub fn checked(
        policy: &SignaturePolicy,
        outcome: SignatureOutcome,
        package: Package,
    ) -> Result<Self, SignatureOutcome> {
        if policy.is_satisfied_by(&outcome) {
            Ok(Self(package))
        } else {
            Err(outcome)
        }
    }

    /// The package.
    #[must_use]
    pub fn package(&self) -> &Package {
        &self.0
    }
}
