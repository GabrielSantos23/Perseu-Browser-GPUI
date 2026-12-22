//! Reading aloud: the parts of an article reader mode hands over, in a voice of Windows' own, on this computer.
//! Chromium's speech has no voices in CEF.
use crate::web::{say, Event, Shared};
use std::sync::{Arc, Mutex};
use windows::core::HSTRING;
use windows::Foundation::TypedEventHandler;
use windows::Media::Playback::MediaPlayer;
use windows::Media::SpeechSynthesis::{SpeechSynthesizer, VoiceInformation};

/// How a part went, as the page is told (page_scripts/reader.js `spoken`).
const ENDED: i32 = 1;
const NO_VOICE: i32 = 2;
const FAILED: i32 = 3;
const TAKEN: i32 = 4;

struct Now { tab: u32, state: Shared, part: u64, player: Option<MediaPlayer>, paused: bool }
/// One at a time, over every window.
static NOW: Mutex<Option<Now>> = Mutex::new(None);

fn tell(state: &Shared, part: u64, how: i32) {
    let parent = state.lock().unwrap().parent;
    say(parent, Event::Spoken(state.clone(), part, how));
}

fn end(now: Option<Now>) {
    if let Some(p) = now.and_then(|n| n.player) { let _ = p.Close(); }
}

/// The tab being read, paused or not: it's not put to sleep.
pub fn tab() -> Option<u32> { NOW.lock().unwrap().as_ref().map(|n| n.tab) }

/// Quiet, if it's `state`'s page that's read: it closed, or went elsewhere.
pub fn stop(state: &Shared) {
    let gone = NOW.lock().unwrap().take_if(|n| Arc::ptr_eq(&n.state, state));
    end(gone);
}

pub fn pause(state: &Shared, paused: bool) {
    let mut now = NOW.lock().unwrap();
    let Some(n) = now.as_mut().filter(|n| Arc::ptr_eq(&n.state, state)) else { return };
    n.paused = paused;
    if let Some(p) = &n.player { let _ = if paused { p.Pause() } else { p.Play() }; }
}

/// `json`: {"part": number, "langs": ["pt-BR"], "rate": 1.25, "text": …}, from the page.
pub fn speak(tab: u32, state: Shared, json: &str) {
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    let (Some(part), Some(text)) = (v["part"].as_u64(), v["text"].as_str()) else { return };
    let langs: Vec<String> = v["langs"].as_array().into_iter().flatten().filter_map(|l| l.as_str().map(str::to_string)).collect();
    let rate = v["rate"].as_f64().unwrap_or(1.0).clamp(0.5, 3.0);
    let text: String = text.chars().take(20_000).collect();
    let was = NOW.lock().unwrap().replace(Now { tab, state: state.clone(), part, player: None, paused: false });
    if let Some(other) = was.as_ref().filter(|n| !Arc::ptr_eq(&n.state, &state)) { tell(&other.state, other.part, TAKEN) }
    end(was);
    std::thread::spawn(move || match start(&state, part, &langs, rate, &text) {
        Ok(true) => {}
        Ok(false) => tell(&state, part, NO_VOICE),
        Err(e) => { eprintln!("speech: {e}"); tell(&state, part, FAILED) }
    });
}

/// Which of the voices' languages reads `lang`: the very one, or another country's.
pub fn pick(voices: &[String], lang: &str) -> Option<usize> {
    let lang = lang.to_lowercase().replace('_', "-");
    let short = |l: &str| l.split('-').next().unwrap_or_default().to_lowercase();
    voices.iter().position(|v| v.to_lowercase() == lang).or_else(|| voices.iter().position(|v| short(v) == short(&lang)))
}

/// Whether there's a voice for it.
fn start(state: &Shared, part: u64, wanted: &[String], rate: f64, text: &str) -> windows::core::Result<bool> {
    let voices: Vec<VoiceInformation> = SpeechSynthesizer::AllVoices()?.into_iter().collect();
    let langs = voices.iter().map(|v| Ok(v.Language()?.to_string())).collect::<windows::core::Result<Vec<_>>>()?;
    let Some(at) = wanted.iter().find_map(|l| pick(&langs, l)) else { return Ok(false) };
    let synth = SpeechSynthesizer::new()?;
    synth.SetVoice(&voices[at])?;
    synth.Options()?.SetSpeakingRate(rate)?;
    let sound = synth.SynthesizeTextToStreamAsync(&HSTRING::from(text))?.join()?;
    let player = MediaPlayer::new()?;
    // The media keys are the pages' players'.
    player.CommandManager()?.SetIsEnabled(false)?;
    // For development: silent.
    if std::env::var_os("PERSEUS_QUIET").is_some() { player.SetVolume(0.0)?; }
    let s = state.clone();
    player.MediaEnded(&TypedEventHandler::new(move |_, _| { tell(&s, part, ENDED); Ok(()) }))?;
    let s = state.clone();
    player.MediaFailed(&TypedEventHandler::new(move |_, _| { tell(&s, part, FAILED); Ok(()) }))?;
    player.SetStreamSource(&sound)?;
    // Another part, or none, may be wanted by now.
    let mut now = NOW.lock().unwrap();
    match now.as_mut().filter(|n| n.part == part && Arc::ptr_eq(&n.state, state)) {
        Some(n) => {
            if !n.paused { player.Play()? }
            n.player = Some(player);
        }
        None => player.Close()?,
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_voice_is_picked_by_language() {
        let v = ["en-US", "pt-BR"].map(String::from);
        assert_eq!([super::pick(&v, "pt_br"), super::pick(&v, "pt"), super::pick(&v, "pt-PT"), super::pick(&v, "en"), super::pick(&v, "fr")], [Some(1), Some(1), Some(1), Some(0), None]);
    }
}
