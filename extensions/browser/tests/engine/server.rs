//! A small server for the pages of a test, on the loopback address only.

use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// The status, more lines of the head, and the body.
type Page = (u16, String, String);

#[derive(Default)]
struct Shared {
    pages: Mutex<HashMap<String, Page>>,
    asked: Mutex<Vec<String>>,
    /// Pages of which the body waits until the path that is named here is asked for.
    held: Mutex<HashMap<String, String>>,
    let_go: Mutex<HashSet<String>>,
    /// How long the server takes for an answer.
    slow: Mutex<HashMap<String, Duration>>,
    goes_on: Condvar,
}

pub struct Server {
    shared: Arc<Shared>,
    port: u16,
}

impl Server {
    pub fn start() -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let shared = Arc::<Shared>::default();
        let serving = Arc::clone(&shared);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let shared = Arc::clone(&serving);
                std::thread::spawn(move || answer(stream, &shared));
            }
        });
        Server { shared, port }
    }

    /// An address on this server.
    pub fn at(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    /// The same page under another name, so of another origin and another site.
    pub fn elsewhere(&self, path: &str) -> String {
        format!("http://localhost:{}{path}", self.port)
    }

    pub fn html(&self, path: &str, body: &str) -> &Server {
        self.page(path, 200, "Content-Type: text/html; charset=utf-8", body)
    }

    pub fn page(&self, path: &str, status: u16, head: &str, body: &str) -> &Server {
        let page = (status, head.to_owned(), body.to_owned());
        self.shared.pages.lock().unwrap().insert(path.into(), page);
        self
    }

    /// Never answers for this path.
    pub fn never(&self, path: &str) {
        self.page(path, 0, "", "");
    }

    /// Answers for a path only after this time.
    pub fn slow(&self, path: &str, time: Duration) {
        self.shared.slow.lock().unwrap().insert(path.into(), time);
    }

    /// Answers for a path, and gives the body only once the other path is asked for.
    pub fn hold(&self, path: &str, until: &str) {
        let mut held = self.shared.held.lock().unwrap();
        held.insert(path.into(), until.into());
        self.shared.let_go.lock().unwrap().remove(until);
    }

    /// Gives the bodies that wait for this path, as if it was asked for.
    pub fn goes_on(&self, until: &str) {
        self.shared.let_go.lock().unwrap().insert(until.into());
        self.shared.goes_on.notify_all();
    }

    /// What was asked for that begins with this, with what stands behind `?`.
    pub fn asked(&self, path: &str) -> Vec<String> {
        let asked = self.shared.asked.lock().unwrap();
        let all = asked.iter().filter(|one| one.starts_with(path));
        all.cloned().collect()
    }
}

fn answer(mut stream: TcpStream, shared: &Shared) {
    let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
    let Some(Ok(first)) = lines.next() else {
        return;
    };
    // Whoever sends a form is not listened to further than its head.
    for line in lines.map_while(Result::ok) {
        if line.is_empty() {
            break;
        }
    }
    let asked = first.split(' ').nth(1).unwrap_or("/").to_owned();
    let path = asked.split('?').next().unwrap_or_default().to_owned();
    shared.asked.lock().unwrap().push(asked);
    shared.let_go.lock().unwrap().insert(path.clone());
    shared.goes_on.notify_all();
    let slow = shared.slow.lock().unwrap().get(&path).copied();
    std::thread::sleep(slow.unwrap_or_default());
    let page = shared.pages.lock().unwrap().get(&path).cloned();
    let (status, head, body) = match page {
        Some(page) => page,
        None => (404, "Content-Type: text/plain".into(), String::new()),
    };
    if status == 0 {
        // Until the other side has had enough.
        let _ = std::io::Read::read(&mut stream, &mut [0]);
        return;
    }
    let head = if head.is_empty() {
        head
    } else {
        format!("{head}\r\n")
    };
    let _ = write!(
        stream,
        "HTTP/1.1 {status} OK\r\n{head}Access-Control-Allow-Origin: *\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let until = shared.held.lock().unwrap().get(&path).cloned();
    if let Some(until) = until {
        let let_go = shared.let_go.lock().unwrap();
        let wait = Duration::from_secs(20);
        let is_held = |all: &mut HashSet<String>| !all.contains(&until);
        drop(shared.goes_on.wait_timeout_while(let_go, wait, is_held));
    }
    let _ = stream.write_all(body.as_bytes());
}
