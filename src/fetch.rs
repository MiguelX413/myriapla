//! Fetches what the page needs, away from the interface's thread.

use myriapla::files::{read, read_texts};
use myriapla::library::{Document, Location};
use myriapla::reader::Fetch;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Duration;

/// How many requests run at a time. More would strain the services.
const WORKERS: usize = 4;
const TIMEOUT: Duration = Duration::from_secs(30);

pub type Found = (Fetch, Result<Vec<Document>, String>);

pub struct Fetcher {
    wanted: Sender<Fetch>,
}

impl Fetcher {
    /// `notify` is called from another thread after each result is sent.
    pub fn new(results: &Sender<Found>, notify: impl Fn() + Clone + Send + 'static) -> Self {
        let (wanted, queue) = mpsc::channel();
        let queue = Arc::new(Mutex::new(queue));
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .https_only(true)
            .build()
            .into();
        for _ in 0..WORKERS {
            let queue = Arc::clone(&queue);
            let agent = agent.clone();
            let results = results.clone();
            let notify = notify.clone();
            thread::spawn(move || {
                while let Some(fetch) = take(&queue) {
                    let found = get(&agent, &fetch.location);
                    if results.send((fetch, found)).is_err() {
                        break;
                    }
                    notify();
                }
            });
        }
        Self { wanted }
    }

    pub fn fetch(&self, fetch: Fetch) {
        self.wanted
            .send(fetch)
            .expect("the workers outlive the fetcher");
    }
}

/// The next thing to fetch, or `None` once the fetcher is gone.
fn take(queue: &Mutex<Receiver<Fetch>>) -> Option<Fetch> {
    queue
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .recv()
        .ok()
}

pub fn get(agent: &ureq::Agent, location: &Location) -> Result<Vec<Document>, String> {
    match location {
        Location::File(path) => Ok(vec![read(path)?]),
        Location::Texts(folder) => read_texts(folder),
        Location::Url(url) => {
            let text = agent
                .get(url)
                .call()
                .and_then(|mut response| response.body_mut().read_to_string())
                .map_err(|error| describe(&error))?;
            Ok(vec![Document {
                name: url.clone(),
                text,
            }])
        }
    }
}

fn describe(error: &ureq::Error) -> String {
    match error {
        ureq::Error::StatusCode(404) => "the service doesn't have this".to_owned(),
        ureq::Error::StatusCode(429) => {
            "the service is refusing requests for now; wait a little".to_owned()
        }
        ureq::Error::StatusCode(code) => format!("the service answered with error {code}"),
        ureq::Error::Timeout(_) => "the service took too long to answer".to_owned(),
        ureq::Error::HostNotFound => "the service can't be reached; are you online?".to_owned(),
        error => error.to_string(),
    }
}
