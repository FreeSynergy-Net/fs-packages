//! The whole chain with real OpenPGP: a test key signs catalog and release, nothing is faked but the key's origin.
use std::collections::HashMap;
use std::fmt::Write;
use std::fs;

use fs_lib_signature::PgpVerifier;
use fs_packages_core::{Format, RunningCheck, SignaturePolicy, Version};
use fs_packages_engine::service::{Fetch, InstallFailure, Installer};
use pgp::composed::{
    ArmorOptions, DetachedSignature, KeyType, SecretKeyParamsBuilder, SignedSecretKey,
};
use pgp::crypto::hash::HashAlgorithm;
use pgp::packet::{SignatureConfig, SignatureType, Subpacket, SubpacketData};
use pgp::types::{Duration as PgpDuration, KeyDetails, KeyVersion, Password, Timestamp};
use sha2::{Digest, Sha256};

struct Map(HashMap<String, Vec<u8>>);
impl Fetch for Map {
    fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        self.0.get(url).cloned().ok_or_else(|| format!("404 {url}"))
    }
}
struct Idle;
impl RunningCheck for Idle {
    fn is_running(&self, _: &str) -> bool {
        false
    }
}

fn key() -> SignedSecretKey {
    SecretKeyParamsBuilder::default()
        .version(KeyVersion::V6)
        .key_type(KeyType::Ed25519)
        .can_certify(true)
        .can_sign(true)
        .primary_user_id("<local@test>".to_owned())
        .build()
        .unwrap()
        .generate(rand::thread_rng())
        .unwrap()
}
fn sign(k: &SignedSecretKey, d: &[u8]) -> Vec<u8> {
    DetachedSignature::sign_binary_data(
        rand::thread_rng(),
        &k.primary_key,
        &Password::empty(),
        HashAlgorithm::Sha512,
        d,
    )
    .unwrap()
    .to_armored_bytes(ArmorOptions::default())
    .unwrap()
}
fn fp(k: &SignedSecretKey) -> String {
    k.fingerprint()
        .as_bytes()
        .iter()
        .fold(String::new(), |mut s, b| {
            let _ = write!(s, "{b:02X}");
            s
        })
}
fn tarball() -> Vec<u8> {
    let mut raw = Vec::new();
    let enc = flate2::write::GzEncoder::new(&mut raw, flate2::Compression::fast());
    let mut b = tar::Builder::new(enc);
    let mut h = tar::Header::new_gnu();
    h.set_size(2);
    h.set_mode(0o755);
    h.set_cksum();
    b.append_data(&mut h, "bin/prog", &b"hi"[..]).unwrap();
    b.into_inner().unwrap().finish().unwrap();
    raw
}

#[test]
#[cfg_attr(
    not(unix),
    ignore = "install needs symbolic links and private files: unsupported-on-windows, Windows port open"
)]
fn local_source_with_an_explicitly_trusted_test_key_installs_a_pre_release() {
    let k = key();
    let tgz = tarball();
    let catalog = format!(
        r#"<components version="1.0"><component type="desktop-application"><id>tasks</id>
<releases><release version="0.6.1-rc.2"><artifacts><artifact type="binary"><location>https://x/t.tar.gz</location>
<checksum type="sha256">{:x}</checksum></artifact></artifacts></release></releases>
<custom><value key="fs:signature">https://x/t.asc</value></custom></component></components>"#,
        Sha256::digest(&tgz)
    );
    let fetch = Map(HashMap::from([
        ("https://x/t.tar.gz".into(), tgz.clone()),
        ("https://x/t.asc".into(), sign(&k, &tgz)),
    ]));
    let public = k
        .to_public_key()
        .to_armored_string(ArmorOptions::default())
        .unwrap();
    let verifier = PgpVerifier::from_armored(&[&public]).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let make = |policy| Installer {
        root: tmp.path().join("root"),
        verifier: &verifier,
        fetch: &fetch,
        running: &Idle,
        prefer: Format::TarGz,
        policy,
    };
    let sig = sign(&k, catalog.as_bytes());
    // Without the explicit opt-in the test key is nobody.
    assert!(matches!(
        make(SignaturePolicy::default()).install(catalog.as_bytes(), &sig, "tasks", None),
        Err(InstallFailure::CatalogSignature(_))
    ));
    assert!(!tmp.path().join("root").exists());
    let v = make(SignaturePolicy::default().also_trusting(&fp(&k)))
        .install(catalog.as_bytes(), &sig, "tasks", None)
        .unwrap();
    assert_eq!(v, Version::parse("0.6.1-rc.2").unwrap());
    assert_eq!(
        fs::read_to_string(tmp.path().join("root/current/tasks/bin/prog")).unwrap(),
        "hi"
    );
}

/// A signature with its own expiry already passed: refused before anything is written, and the message says why.
#[test]
fn an_expired_signature_is_refused_with_the_reason() {
    let k = key();
    let now = u32::try_from(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs(),
    )
    .unwrap();
    let catalog = b"<components version=\"1.0\"></components>";
    let mut config = SignatureConfig::v6(
        rand::thread_rng(),
        SignatureType::Binary,
        k.primary_key.algorithm(),
        HashAlgorithm::Sha512,
    )
    .unwrap();
    config.hashed_subpackets = [
        SubpacketData::SignatureCreationTime(Timestamp::from_secs(now)),
        SubpacketData::SignatureExpirationTime(PgpDuration::from_secs(1)),
        SubpacketData::IssuerFingerprint(k.fingerprint()),
    ]
    .into_iter()
    .map(|d| Subpacket::regular(d).unwrap())
    .collect();
    let sig = DetachedSignature::new(
        config
            .sign(&k.primary_key, &Password::empty(), &catalog[..])
            .unwrap(),
    )
    .to_armored_bytes(ArmorOptions::default())
    .unwrap();
    std::thread::sleep(std::time::Duration::from_secs(3));
    let public = k
        .to_public_key()
        .to_armored_string(ArmorOptions::default())
        .unwrap();
    let verifier = PgpVerifier::from_armored(&[&public]).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let fetch = Map(HashMap::new());
    let failure = Installer {
        root: tmp.path().join("root"),
        verifier: &verifier,
        fetch: &fetch,
        running: &Idle,
        prefer: Format::TarGz,
        policy: SignaturePolicy::default().also_trusting(&fp(&k)),
    }
    .install(catalog, &sig, "tasks", None)
    .unwrap_err();
    assert!(
        failure.to_string().contains("SignatureExpired"),
        "{failure}"
    );
    assert!(!tmp.path().join("root").exists());
}
