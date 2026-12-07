//! Tests of the signature gate: no valid signature from the trusted key, no `VerifiedPackage`.
mod common;
use common::*;
use fs_lib_signature::{PgpVerifier, Refusal};
use fs_packages_core::*;

#[test]
fn only_valid_signature_of_trusted_key_admits() {
    let policy = SignaturePolicy::default();
    assert!(VerifiedPackage::checked(&policy, good(), pkg((1, 0, 0))).is_ok());
    for bad in [
        SignatureOutcome::Invalid,
        SignatureOutcome::Missing,
        SignatureOutcome::UnknownKey {
            issuer: "DEADBEEF".into(),
        },
        SignatureOutcome::Refused {
            fingerprint: Some(TRUSTED_FINGERPRINT.into()),
            reason: Refusal::Revoked,
        },
        SignatureOutcome::Refused {
            fingerprint: Some(TRUSTED_FINGERPRINT.into()),
            reason: Refusal::KeyExpired,
        },
        SignatureOutcome::Valid {
            fingerprint: "DEADBEEF".into(),
        },
    ] {
        assert_eq!(
            VerifiedPackage::checked(&policy, bad.clone(), pkg((1, 0, 0))),
            Err(bad)
        );
    }
}

#[test]
fn missing_signature_never_passes_through_a_verifier() {
    let v = FixedVerifier(SignatureOutcome::Missing);
    let outcome = v.verify(b"data", None);
    assert!(
        VerifiedPackage::checked(&SignaturePolicy::default(), outcome, pkg((1, 0, 0))).is_err()
    );
}

#[test]
fn built_in_fingerprint_is_the_documented_one() {
    assert_eq!(
        TRUSTED_FINGERPRINT,
        "16A4A3EE563AEF51FCF0C55DED7B57C4A1904342"
    );
}

/// Guards the lift of `fs-lib-signature`: the built-in verifier must trust exactly the documented key.
#[test]
fn built_in_verifier_trusts_only_the_documented_key() {
    assert_eq!(
        PgpVerifier::builtin().fingerprints(),
        vec![TRUSTED_FINGERPRINT.to_owned()]
    );
}
