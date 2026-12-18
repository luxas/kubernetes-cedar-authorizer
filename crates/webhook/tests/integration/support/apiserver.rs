//! A stand-in for the API server's Namespaces, over plain HTTP on loopback: `GET /api/v1/namespaces/<name>` answers
//! the Namespace with the given metadata, a 404 for another name, nothing at all (`hang`), or one error status for
//! every name (`start_failing`). The webhook reads it
//! with the kubeconfig `kubeconfig`.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::{json, Value};

static NEXT: AtomicU32 = AtomicU32::new(0);

pub struct ApiServer {
    pub kubeconfig: PathBuf,
    namespaces: Arc<Mutex<BTreeMap<String, Value>>>,
}

impl ApiServer {
    /// Serves the Namespaces `namespaces` (name to `metadata.labels`); with `hang`, answers no request.
    pub fn start(namespaces: BTreeMap<String, Value>, hang: bool) -> ApiServer {
        Self::start_with(namespaces, if hang { Mode::Hang } else { Mode::Serve })
    }

    /// Answers every request with `status` (403: the webhook's RBAC is missing; 500: the API server fails).
    pub fn start_failing(status: u16) -> ApiServer {
        Self::start_with(BTreeMap::new(), Mode::Fail(status))
    }

    fn start_with(namespaces: BTreeMap<String, Value>, mode: Mode) -> ApiServer {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let namespaces = Arc::new(Mutex::new(namespaces));
        let served = namespaces.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let namespaces = served.clone();
                std::thread::spawn(move || serve(stream, &namespaces, mode));
            }
        });
        let kubeconfig = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "apiserver-{}-{}.kubeconfig",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::SeqCst)
        ));
        let config = json!({
            "apiVersion": "v1", "kind": "Config",
            "clusters": [{"name": "fake", "cluster": {"server": format!("http://127.0.0.1:{port}")}}],
            "users": [{"name": "fake", "user": {}}],
            "contexts": [{"name": "fake", "context": {"cluster": "fake", "user": "fake"}}],
            "current-context": "fake",
        });
        std::fs::write(&kubeconfig, config.to_string()).unwrap();
        ApiServer {
            kubeconfig,
            namespaces,
        }
    }

    /// Serves `namespaces` from now on.
    pub fn set(&self, namespaces: BTreeMap<String, Value>) {
        *self.namespaces.lock().unwrap() = namespaces;
    }
}

/// Answers the requests of one connection, which the client keeps alive.
#[derive(Clone, Copy)]
enum Mode {
    Serve,
    Hang,
    Fail(u16),
}

fn serve(stream: TcpStream, namespaces: &Mutex<BTreeMap<String, Value>>, mode: Mode) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut writer = stream;
    loop {
        let mut request_line = String::new();
        if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
            return;
        }
        loop {
            let mut header = String::new();
            if reader.read_line(&mut header).unwrap_or(0) == 0 || header == "\r\n" {
                break;
            }
        }
        if let Mode::Hang = mode {
            std::thread::sleep(Duration::from_secs(60));
            return;
        }
        let path = request_line.split(' ').nth(1).unwrap_or_default();
        let name = path.strip_prefix("/api/v1/namespaces/").unwrap_or_default();
        let labels = namespaces.lock().unwrap().get(name).cloned();
        let (status, body) = match (mode, labels) {
            (Mode::Fail(code), _) => (
                if code == 403 {
                    "403 Forbidden"
                } else {
                    "500 Internal Server Error"
                },
                json!({"apiVersion": "v1", "kind": "Status", "status": "Failure",
                       "message": format!("the stand-in answers {code}"), "code": code}),
            ),
            (_, Some(labels)) => (
                "200 OK",
                json!({"apiVersion": "v1", "kind": "Namespace",
                       "metadata": {"name": name, "uid": "u-1", "labels": labels}}),
            ),
            (_, None) => (
                "404 Not Found",
                json!({"apiVersion": "v1", "kind": "Status", "status": "Failure",
                       "message": format!("namespaces {name:?} not found"), "reason": "NotFound", "code": 404}),
            ),
        };
        let body = body.to_string();
        let response = format!(
            "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{body}",
            body.len()
        );
        if writer.write_all(response.as_bytes()).is_err() {
            return;
        }
    }
}
