//! A fake embedder on this machine, in the OpenAI shape: POST /v1/embeddings
//! with a model and a list of texts. It never calls out. Each vector counts a
//! few topic words, and it knows German for water and garden, as a real model
//! does, so a question in German finds an English note.
#![allow(dead_code)] // Each test file uses only a part.

use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};

const TOPICS: [&str; 5] = ["water", "soil", "sun", "journal", "bread"];
const GERMAN: [(&str, &str); 3] = [("wasser", "water"), ("gießen", "water"), ("brot", "bread")];

/// What the fake saw.
#[derive(Default)]
pub struct Seen {
    pub texts: Vec<String>,
    pub keys: Vec<String>,
    pub models: Vec<String>,
}

pub struct Fake {
    pub url: String,
    pub seen: Arc<Mutex<Seen>>,
}

pub fn vector_of(text: &str) -> Vec<f64> {
    let mut text = text.to_lowercase();
    for (word, english) in GERMAN {
        text = text.replace(word, english);
    }
    let mut v: Vec<f64> = TOPICS
        .iter()
        .map(|w| text.matches(w).count() as f64)
        .collect();
    v.push(0.05);
    v
}

impl Fake {
    pub fn start() -> Fake {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!(
            "http://127.0.0.1:{}/v1",
            listener.local_addr().unwrap().port()
        );
        let seen = Arc::new(Mutex::new(Seen::default()));
        let shared = Arc::clone(&seen);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                answer(stream, &shared);
            }
        });
        Fake { url, seen }
    }

    pub fn texts(&self) -> Vec<String> {
        self.seen.lock().unwrap().texts.clone()
    }
}

fn answer(stream: TcpStream, seen: &Mutex<Seen>) {
    let mut reader = BufReader::new(stream.try_clone().unwrap());
    let mut first = String::new();
    reader.read_line(&mut first).unwrap();
    let mut length = 0;
    let mut key = String::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        let (name, value) = line.split_once(':').unwrap_or((line, ""));
        match name.to_ascii_lowercase().as_str() {
            "content-length" => length = value.trim().parse().unwrap(),
            "authorization" => key = value.trim().to_string(),
            _ => {}
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    let (status, reply) = if first.starts_with("POST /v1/embeddings ") {
        let request: Value = serde_json::from_slice(&body).unwrap();
        let texts: Vec<String> = request["input"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t.as_str().unwrap().to_string())
            .collect();
        let mut s = seen.lock().unwrap();
        s.keys.push(key);
        s.models
            .push(request["model"].as_str().unwrap_or_default().to_string());
        s.texts.extend(texts.iter().cloned());
        // In reverse, as the index says where each one belongs.
        let data: Vec<Value> = texts
            .iter()
            .enumerate()
            .rev()
            .map(|(i, t)| json!({"object": "embedding", "index": i, "embedding": vector_of(t)}))
            .collect();
        (
            "200 OK",
            json!({"object": "list", "data": data}).to_string(),
        )
    } else {
        (
            "404 Not Found",
            json!({"message": "no such path"}).to_string(),
        )
    };
    let mut stream = stream;
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}",
        reply.len()
    );
}
