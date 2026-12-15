//! Support for the integration tests: starts the real `kubernetes-cedar-authorizer` binary over TLS and
//! talks to it with `curl`.
//!
//! The server binds `0.0.0.0:$PORT` (that is what the binary does today), so the port is reachable from
//! other machines while a test runs. The certificate is a throwaway made with `openssl` for each server.
//! Needs `openssl` and `curl` on the `PATH`.

use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

pub const SCHEMA: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/cedar_authorizer/testfiles/simple.cedarschema"
);
pub const POLICIES: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/src/cedar_authorizer/testfiles/simple.cedar"
);

static NEXT: AtomicU32 = AtomicU32::new(0);

pub struct Server {
    child: Child,
    port: u16,
    ca: PathBuf,
}

impl Server {
    /// Starts the binary with the fixture schema and policies, plus `extra_env`.
    pub fn start(extra_env: &[(&str, &str)]) -> Server {
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "server-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let (cert, key) = (dir.join("server.crt"), dir.join("server.key"));
        make_certificate(&dir, &cert, &key);

        // Bind and drop to find a free port. Another process can take it before the server binds, so retry.
        let mut last = String::new();
        for _ in 0..5 {
            let port = TcpListener::bind("127.0.0.1:0")
                .unwrap()
                .local_addr()
                .unwrap()
                .port();
            let mut cmd = Command::new(env!("CARGO_BIN_EXE_kubernetes-cedar-authorizer"));
            cmd.env("PORT", port.to_string())
                .env("TLS_CERT_PATH", &cert)
                .env("TLS_KEY_PATH", &key)
                .env("CEDAR_SCHEMA_FILE", SCHEMA)
                .env("CEDAR_POLICY_FILE", POLICIES)
                .env_remove("AUTHORIZATION_RESPONSE_TYPE")
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            for (k, v) in extra_env {
                cmd.env(k, v);
            }
            let child = cmd.spawn().expect("the server binary starts");
            let mut server = Server {
                child,
                port,
                ca: cert.clone(),
            };
            match server.wait_ready() {
                Ok(()) => return server,
                Err(e) => last = e,
            }
        }
        panic!("the server did not start: {last}");
    }

    fn wait_ready(&mut self) -> Result<(), String> {
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end {
            if let Some(status) = self.child.try_wait().unwrap() {
                return Err(format!("the server exited with {status}"));
            }
            if matches!(self.curl("GET", "/readyz", None), Ok((200, _))) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Err("the server was not ready after 10s".into())
    }

    /// Returns the HTTP status and the body.
    #[allow(dead_code)] // not every test target makes GET requests
    pub fn get(&self, path: &str) -> (u16, String) {
        self.curl("GET", path, None).unwrap()
    }

    pub fn post(&self, path: &str, body: &str) -> (u16, String) {
        self.curl("POST", path, Some(body)).unwrap()
    }

    fn curl(&self, method: &str, path: &str, body: Option<&str>) -> Result<(u16, String), String> {
        let mut cmd = Command::new("curl");
        cmd.args(["--silent", "--show-error", "--max-time", "60", "--cacert"])
            .arg(&self.ca)
            .args(["--request", method, "--write-out", "\n%{http_code}"]);
        if let Some(body) = body {
            cmd.args([
                "--header",
                "content-type: application/json",
                "--data-binary",
                body,
            ]);
        }
        cmd.arg(format!("https://127.0.0.1:{}{path}", self.port));
        let out = cmd.output().map_err(|e| format!("curl: {e}"))?;
        if !out.status.success() {
            return Err(format!(
                "curl failed: {}",
                String::from_utf8_lossy(&out.stderr)
            ));
        }
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let (body, code) = text
            .rsplit_once('\n')
            .ok_or("no status code in the curl output")?;
        Ok((
            code.trim()
                .parse()
                .map_err(|_| format!("bad status code {code:?}"))?,
            body.to_string(),
        ))
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A self-signed certificate for 127.0.0.1. The config is a file because `openssl req -addext` needs OpenSSL 1.1.1.
fn make_certificate(dir: &Path, cert: &Path, key: &Path) {
    let conf = dir.join("openssl.cnf");
    std::fs::write(
        &conf,
        "[req]\ndistinguished_name=dn\nprompt=no\nx509_extensions=ext\n[dn]\nCN=localhost\n[ext]\nsubjectAltName=DNS:localhost,IP:127.0.0.1\n",
    )
    .unwrap();
    let out = Command::new("openssl")
        .args([
            "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "2", "-config",
        ])
        .arg(&conf)
        .arg("-keyout")
        .arg(key)
        .arg("-out")
        .arg(cert)
        .output()
        .expect("openssl is installed");
    assert!(
        out.status.success(),
        "openssl failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}
