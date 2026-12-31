//! The TLS certificates of the webhook in the tests, made the same way for the kind cluster and the integration tests.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::{Duration, SystemTime};

use anyhow::Result;
use rcgen::{
    BasicConstraints, CertificateParams, DnType, ExtendedKeyUsagePurpose, IsCa, KeyPair,
    KeyUsagePurpose,
};

/// Throwaway certificates in `dir`: a CA (ca.crt), a server certificate for 127.0.0.1 and localhost signed by it
/// (server.crt, server.key), and a client certificate signed by it (client.crt, client.key), which the API server of
/// the kind cluster presents to the webhook. The key of the CA is not kept.
// shortcut: valid for a year, and the kind cluster keeps them while it is reused; a cluster older than that needs
// `make kind-delete`. Renew them on start if clusters ever live that long.
pub fn gen_certs(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let not_after = SystemTime::now() + Duration::from_secs(365 * 24 * 60 * 60);
    let mut ca = CertificateParams::default();
    ca.distinguished_name
        .push(DnType::CommonName, "kubernetes-cedar-authorizer-ca");
    ca.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    ca.key_usages = vec![KeyUsagePurpose::KeyCertSign, KeyUsagePurpose::CrlSign];
    ca.not_after = not_after.into();
    let ca_key = KeyPair::generate()?;
    let ca_cert = ca.self_signed(&ca_key)?;
    let mut server =
        CertificateParams::new(vec!["127.0.0.1".to_string(), "localhost".to_string()])?;
    server
        .distinguished_name
        .push(DnType::CommonName, "kubernetes-cedar-authorizer");
    server.not_after = not_after.into();
    let key = KeyPair::generate()?;
    let cert = server.signed_by(&key, &ca_cert, &ca_key)?;
    std::fs::write(dir.join("ca.crt"), ca_cert.pem())?;
    std::fs::write(dir.join("server.crt"), cert.pem())?;
    let mut client = CertificateParams::default();
    client
        .distinguished_name
        .push(DnType::CommonName, "kube-apiserver");
    client.extended_key_usages = vec![ExtendedKeyUsagePurpose::ClientAuth];
    client.not_after = not_after.into();
    let client_key = KeyPair::generate()?;
    let client_cert = client.signed_by(&client_key, &ca_cert, &ca_key)?;
    std::fs::write(dir.join("client.crt"), client_cert.pem())?;
    for (name, key) in [("server.key", &key), ("client.key", &client_key)] {
        let key_path = dir.join(name);
        std::fs::write(&key_path, key.serialize_pem())?;
        // read inside the kind node by other users (the webhook's, the API server's); the keys are throwaways
        std::fs::set_permissions(&key_path, std::fs::Permissions::from_mode(0o644))?;
    }
    Ok(())
}
