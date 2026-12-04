//! The embedder: it turns texts into vectors, lists of numbers whose closeness
//! says how close the texts are in meaning, in any language the model knows.
//!
//! One client speaks the common web form that Mistral, OpenAI and local servers
//! such as Ollama all speak: `POST <address>/embeddings` with a model and the
//! texts, and an answer with one vector per text. As for Dropbox, the request
//! goes through the `curl` program, so orgthread needs no web library. The key
//! stays in the environment of curl: it is never in a command line, a file or a
//! message. The texts go through a pipe, never to a disk.

use crate::settings;
use serde_json::{Value, json};
use std::io::{self, Write};
use std::process::{Command, Stdio};
use std::time::Duration;

/// The name under which curl gets the key from its environment.
const KEY: &str = settings::EMBED_KEY;
/// The most texts in one request.
const BATCH: usize = 16;
/// The most characters of the texts of one request.
const BATCH_CHARS: usize = 24_000;
/// How often a busy or failing embedder is asked again.
const TRIES: u32 = 5;

/// Anything that turns texts into vectors of length 1. The tests use a fake one.
pub trait Embedder {
    /// The name of the model, kept with each vector.
    fn model(&self) -> &str;
    /// One vector per text, in the order of the texts, each of length 1.
    fn embed(&self, texts: &[String]) -> io::Result<Vec<Vec<f32>>>;
}

/// The texts in groups small enough for one request each, embedded in order.
pub fn embed_all(embedder: &dyn Embedder, texts: &[String]) -> io::Result<Vec<Vec<f32>>> {
    let mut out = Vec::with_capacity(texts.len());
    let mut start = 0;
    while start < texts.len() {
        let mut end = start;
        let mut chars = 0;
        while end < texts.len() && end - start < BATCH {
            chars += texts[end].chars().count();
            if end > start && chars > BATCH_CHARS {
                break;
            }
            end += 1;
        }
        let vectors = embedder.embed(&texts[start..end])?;
        if vectors.len() != end - start {
            return Err(io::Error::other(format!(
                "the embedder gave {} vectors for {} texts",
                vectors.len(),
                end - start
            )));
        }
        out.extend(vectors);
        start = end;
    }
    Ok(out)
}

/// The vector scaled to length 1, so that the dot product of two vectors is
/// their cosine: 1 for the same direction, 0 for none in common.
pub fn unit(mut vector: Vec<f32>) -> io::Result<Vec<f32>> {
    let length = vector.iter().map(|x| x * x).sum::<f32>().sqrt();
    if !length.is_finite() || length == 0.0 {
        return Err(io::Error::other("the embedder gave an empty vector"));
    }
    for x in &mut vector {
        *x /= length;
    }
    Ok(vector)
}

/// The dot product of two vectors of the same length.
pub fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// A vector as SQLite keeps it: 4 bytes per number, little end first.
pub fn to_bytes(vector: &[f32]) -> Vec<u8> {
    vector.iter().flat_map(|x| x.to_le_bytes()).collect()
}

/// A vector from its bytes. `None` when the length is not a multiple of 4.
pub fn from_bytes(bytes: &[u8]) -> Option<Vec<f32>> {
    if !bytes.len().is_multiple_of(4) {
        return None;
    }
    let numbers = bytes
        .as_chunks::<4>()
        .0
        .iter()
        .map(|c| f32::from_le_bytes(*c))
        .collect();
    Some(numbers)
}

/// The embedder of the settings, at its address on the web or on this machine.
pub struct WebEmbedder {
    url: String,
    model: String,
    key: String,
    /// The first wait before a new try. It doubles each time.
    pause: Duration,
}

impl WebEmbedder {
    pub fn new(url: &str, model: &str, key: &str) -> Self {
        WebEmbedder {
            url: url.trim_end_matches('/').to_string(),
            model: model.to_string(),
            key: key.to_string(),
            pause: Duration::from_secs(2),
        }
    }

    /// The embedder of the settings with the model `model`, or `None` when
    /// `ORGTHREAD_EMBED_URL` is not set: then search by meaning is off.
    pub fn from_settings(model: &str) -> Option<Self> {
        let url = settings::embed_url()?;
        Some(Self::new(&url, model, &settings::embed_key()))
    }

    /// A shorter first wait, for a test.
    pub fn with_pause(mut self, pause: Duration) -> Self {
        self.pause = pause;
        self
    }

    /// One request: the status and the body of the answer.
    fn post(&self, body: &[u8]) -> io::Result<(u16, Vec<u8>)> {
        let mut curl = Command::new("curl");
        curl.args(["-sS", "-X", "POST", "--max-time", "120"])
            .args(["-w", "\n%{http_code}"])
            .args(["-H", "Content-Type: application/json"]);
        if !self.key.is_empty() {
            curl.args(["--variable", &format!("%{KEY}")]).args([
                "--expand-header",
                &format!("Authorization: Bearer {{{{{KEY}}}}}"),
            ]);
        }
        curl.args(["--data-binary", "@-"])
            .arg(format!("{}/embeddings", self.url))
            .env(KEY, &self.key)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = curl
            .spawn()
            .map_err(|e| io::Error::other(format!("could not start curl: {e}")))?;
        let stdin = child.stdin.take();
        let output = std::thread::scope(|scope| {
            if let Some(mut stdin) = stdin {
                scope.spawn(move || {
                    let _ = stdin.write_all(body);
                });
            }
            child.wait_with_output()
        })?;
        if !output.status.success() {
            let said = String::from_utf8_lossy(&output.stderr);
            return Err(io::Error::other(format!(
                "curl could not reach the embedder: {}",
                said.trim()
            )));
        }
        let mut out = output.stdout;
        let at = out
            .iter()
            .rposition(|b| *b == b'\n')
            .ok_or_else(|| io::Error::other("curl gave no status"))?;
        let status = String::from_utf8_lossy(&out[at + 1..])
            .trim()
            .parse::<u16>()
            .map_err(|_| io::Error::other("curl gave no status"))?;
        out.truncate(at);
        Ok((status, out))
    }
}

/// The vectors of an answer, in the order of the texts, each of length 1.
fn vectors_of(body: &[u8], count: usize) -> io::Result<Vec<Vec<f32>>> {
    let v: Value = serde_json::from_slice(body)
        .map_err(|e| io::Error::other(format!("the embedder gave no JSON: {e}")))?;
    let data = v["data"]
        .as_array()
        .ok_or_else(|| io::Error::other("the embedder gave no data"))?;
    let mut found: Vec<(u64, Vec<f32>)> = Vec::with_capacity(data.len());
    for (n, item) in data.iter().enumerate() {
        let numbers = item["embedding"]
            .as_array()
            .ok_or_else(|| io::Error::other("the embedder gave an item with no embedding"))?;
        let vector: Option<Vec<f32>> = numbers
            .iter()
            .map(|x| x.as_f64().map(|x| x as f32))
            .collect();
        let vector =
            vector.ok_or_else(|| io::Error::other("the embedder gave a number that is not one"))?;
        let index = item["index"].as_u64().unwrap_or(n as u64);
        found.push((index, unit(vector)?));
    }
    found.sort_by_key(|(index, _)| *index);
    if found.len() != count {
        return Err(io::Error::other(format!(
            "the embedder gave {} vectors for {count} texts",
            found.len()
        )));
    }
    Ok(found.into_iter().map(|(_, v)| v).collect())
}

/// The reason in an error answer, short, and never the texts that were sent.
fn reason_of(status: u16, body: &[u8]) -> String {
    let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
    let message = v["message"]
        .as_str()
        .or_else(|| v["error"]["message"].as_str())
        .or_else(|| v["error"].as_str())
        .or_else(|| v["detail"].as_str())
        .unwrap_or("");
    let short: String = message.chars().take(120).collect();
    format!("the embedder answered {status} {short}")
        .trim_end()
        .to_string()
}

impl Embedder for WebEmbedder {
    fn model(&self) -> &str {
        &self.model
    }

    fn embed(&self, texts: &[String]) -> io::Result<Vec<Vec<f32>>> {
        let body = json!({"model": self.model, "input": texts}).to_string();
        let mut pause = self.pause;
        let mut last = String::new();
        for attempt in 1..=TRIES {
            match self.post(body.as_bytes()) {
                Ok((200, answer)) => return vectors_of(&answer, texts.len()),
                // Busy, or a passing fault on its side: ask again later.
                Ok((status @ (429 | 500..=599), answer)) => last = reason_of(status, &answer),
                Ok((status, answer)) => return Err(io::Error::other(reason_of(status, &answer))),
                Err(e) => last = e.to_string(),
            }
            if attempt < TRIES {
                std::thread::sleep(pause);
                pause *= 2;
            }
        }
        Err(io::Error::other(last))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vector_gets_length_1_and_survives_its_bytes() {
        let v = unit(vec![3.0, 4.0]).unwrap();
        assert_eq!(v, [0.6, 0.8]);
        assert!((dot(&v, &v) - 1.0).abs() < 1e-6);
        assert_eq!(from_bytes(&to_bytes(&v)).unwrap(), v);
        assert!(from_bytes(&[1, 2, 3]).is_none());
        assert!(unit(vec![0.0, 0.0]).is_err());
    }

    #[test]
    fn an_answer_gives_the_vectors_in_the_order_of_the_texts() {
        let body =
            br#"{"data": [{"index": 1, "embedding": [0, 2]}, {"index": 0, "embedding": [5, 0]}]}"#;
        assert_eq!(
            vectors_of(body, 2).unwrap(),
            [vec![1.0, 0.0], vec![0.0, 1.0]]
        );
        assert!(vectors_of(body, 3).is_err());
        assert!(vectors_of(b"not json", 1).is_err());
    }

    #[test]
    fn an_error_names_the_status_and_the_message_and_no_text() {
        let body = br#"{"message": "Unauthorized", "input": ["a secret note"]}"#;
        let reason = reason_of(401, body);
        assert_eq!(reason, "the embedder answered 401 Unauthorized");
        assert_eq!(reason_of(500, b"<html>"), "the embedder answered 500");
    }

    /// One vector per text: its length in characters, and 1.
    struct Counter(std::cell::RefCell<Vec<usize>>);

    impl Embedder for Counter {
        fn model(&self) -> &str {
            "counter"
        }
        fn embed(&self, texts: &[String]) -> io::Result<Vec<Vec<f32>>> {
            self.0.borrow_mut().push(texts.len());
            texts
                .iter()
                .map(|t| unit(vec![t.len() as f32, 1.0]))
                .collect()
        }
    }

    #[test]
    fn many_texts_go_in_groups_and_come_back_in_order() {
        let counter = Counter(Default::default());
        let mut texts: Vec<String> = (0..40).map(|i| "x".repeat(i)).collect();
        texts.push("y".repeat(30_000));
        let vectors = embed_all(&counter, &texts).unwrap();
        assert_eq!(vectors.len(), 41);
        assert_eq!(*counter.0.borrow(), [16, 16, 8, 1]);
        assert!(vectors[3][0] > vectors[2][0]);
    }
}
