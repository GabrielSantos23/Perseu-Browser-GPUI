//! Names the song that is playing: a few seconds of the computer's sound,
//! made into Shazam's signature here and looked up by Shazam. Only the
//! signature leaves, never the sound itself.

#[cfg(windows)]
mod capture;
mod signature;

use std::time::Duration;

use serde_json::{json, Value};
use signature::Signature;

/// When Shazam is asked, by how long it has heard: often it knows a song in
/// 3 s, and it is asked again with more until 10 s, short of its limit of 12.
const ASK_AT: [Duration; 3] = [
    Duration::from_secs(3),
    Duration::from_secs(6),
    Duration::from_secs(10),
];

/// A song Shazam named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Song {
    pub title: String,
    pub artist: String,
}

/// What listening came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Found(Song),
    /// Shazam heard it, but knows no song that sounds like it.
    NoMatch,
    /// Nothing could be heard: nothing was playing, or it was muted.
    Silence,
}

/// Listens, asking Shazam as it goes until it names the song. Blocks for up
/// to the last of [`ASK_AT`] and the requests, so keep it off the main thread.
pub fn identify() -> Result<Outcome, String> {
    let mut outcome = Ok(Outcome::Silence);
    record(&ASK_AT, &mut |samples| {
        outcome = name(samples);
        // A song or a failure ends it; silence or no match yet may change.
        !matches!(outcome, Ok(Outcome::Silence | Outcome::NoMatch))
    })?;
    outcome
}

/// What Shazam says `samples` are.
fn name(samples: &[i16]) -> Result<Outcome, String> {
    // The quietest music is far above this; silence and dither are not.
    if samples.iter().all(|sample| sample.unsigned_abs() < 64) {
        return Ok(Outcome::Silence);
    }
    let response = ask_shazam(&Signature::of(samples))?;
    Ok(read_answer(&response))
}

#[cfg(windows)]
fn record(checks: &[Duration], heard: &mut dyn FnMut(&[i16]) -> bool) -> Result<(), String> {
    capture::record(checks, heard)
}

#[cfg(not(windows))]
fn record(_: &[Duration], _: &mut dyn FnMut(&[i16]) -> bool) -> Result<(), String> {
    Err("listening is only built for Windows".into())
}

fn ask_shazam(signature: &Signature) -> Result<Value, String> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|time| time.as_millis() as u32)
        .unwrap_or(0);
    let body = json!({
        "geolocation": { "altitude": 300, "latitude": 45, "longitude": 2 },
        "signature": {
            "samplems": signature.duration_ms(),
            "timestamp": now,
            "uri": signature.to_uri(),
        },
        "timestamp": now,
        "timezone": "Europe/Paris",
    });
    let url = format!(
        "https://amp.shazam.com/discovery/v5/en/US/android/-/tag/{}/{}",
        uuid().to_uppercase(),
        uuid()
    );
    let response = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(20))
        .build()
        .post(&url)
        .query("sync", "true")
        .query("webv3", "true")
        .query("sampling", "true")
        .query("connected", "")
        .query("shazamapiversion", "v3")
        .query("sharehub", "true")
        .query("video", "v3")
        // What SongRec sends: the endpoint is the one Shazam's Android app uses.
        .set(
            "User-Agent",
            "Dalvik/2.1.0 (Linux; U; Android 5.0.2; VS980 4G Build/LRX22G)",
        )
        .set("Content-Language", "en_US")
        .set("Content-Type", "application/json")
        .send_string(&body.to_string())
        .map_err(|error| {
            log::warn!("song recognition: {error}");
            "Shazam could not be reached".to_string()
        })?;
    let text = response
        .into_string()
        .map_err(|_| "Shazam's answer could not be read".to_string())?;
    serde_json::from_str(&text).map_err(|_| "Shazam's answer could not be read".into())
}

/// The song in Shazam's answer, if it named one.
fn read_answer(response: &Value) -> Outcome {
    let field = |name| {
        response["track"][name]
            .as_str()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(|text| text.chars().take(120).collect::<String>())
    };
    match (field("title"), field("subtitle")) {
        (Some(title), artist) => Outcome::Found(Song {
            title,
            artist: artist.unwrap_or_default(),
        }),
        (None, _) => Outcome::NoMatch,
    }
}

/// A random version 4 UUID.
fn uuid() -> String {
    use ring::rand::SecureRandom as _;
    let mut bytes = [0u8; 16];
    // Never fails on Windows; a zero id would still be a valid request.
    let _ = ring::rand::SystemRandom::new().fill(&mut bytes);
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    format!(
        "{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_with_a_track_names_the_song() {
        let answer =
            json!({ "matches": [{}], "track": { "title": " Song ", "subtitle": "Artist" } });
        assert_eq!(
            read_answer(&answer),
            Outcome::Found(Song {
                title: "Song".into(),
                artist: "Artist".into()
            })
        );
    }

    #[test]
    fn an_answer_without_a_track_is_no_match() {
        assert_eq!(read_answer(&json!({ "matches": [] })), Outcome::NoMatch);
        assert_eq!(
            read_answer(&json!({ "track": { "title": "" } })),
            Outcome::NoMatch
        );
    }

    /// Names what is playing: cargo test -- --ignored names_what_is_playing --nocapture
    #[test]
    #[ignore = "needs a song playing"]
    fn names_what_is_playing() {
        let started = std::time::Instant::now();
        println!("{:?} in {:?}", identify(), started.elapsed());
    }

    #[test]
    fn a_uuid_is_version_4() {
        let id = uuid();
        assert_eq!(id.len(), 36);
        assert_eq!(&id[14..15], "4");
        assert!(matches!(&id[19..20], "8" | "9" | "a" | "b"));
    }
}
