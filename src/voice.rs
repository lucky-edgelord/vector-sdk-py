//! Voice Channels: 48 kHz mono 16-bit PCM in and out. PCM crosses as little-endian `bytes`.

use std::sync::Arc;

use pyo3::prelude::*;
use vector_sdk::voice::{Speech, Utterance, Utterances};
use vector_sdk::VoiceCall;

use crate::convert::{bytes_to_pcm, err, json_of, pcm_to_bytes, Bytes, Json};

macro_rules! fut {
    ($py:ident, $($body:tt)*) => {
        pyo3_async_runtimes::tokio::future_into_py($py, async move { $($body)* })
    };
}

/// A bot's place in a voice Channel's call.
#[pyclass(module = "vector._native")]
pub struct NativeVoiceCall {
    call: Arc<VoiceCall>,
    /// The visualizer on this call's camera; it is fed what the call says.
    #[cfg(feature = "video")]
    visualizer: Arc<std::sync::Mutex<Option<vector_milkdrop::sdk::Live>>>,
}

impl NativeVoiceCall {
    pub fn new(call: VoiceCall) -> Self {
        NativeVoiceCall {
            call: Arc::new(call),
            #[cfg(feature = "video")]
            visualizer: Default::default(),
        }
    }

    #[allow(unused_variables)]
    fn visualize(&self, pcm: &[i16], channels: u16) {
        #[cfg(feature = "video")]
        if let Some(live) = self.visualizer.lock().unwrap().as_ref() {
            live.audio(pcm, channels);
        }
    }
}

#[cfg(feature = "video")]
fn pick_preset(live: &vector_milkdrop::sdk::Live, preset: &str) -> PyResult<()> {
    if !live.set_preset_by_name(preset) {
        let i: i64 = preset.parse().map_err(|_| pyo3::exceptions::PyValueError::new_err(format!("no preset {preset:?}")))?;
        live.set_preset(i);
    }
    Ok(())
}

/// Every visualizer preset's name, in order.
#[cfg(feature = "video")]
#[pyfunction]
pub fn visualizer_presets() -> Vec<&'static str> {
    vector_milkdrop::Visualizer::preset_names()
}

/// A camera or screen being sent. `frames` when the program draws the pictures itself.
#[cfg(feature = "video")]
#[pyclass(module = "vector._native")]
pub struct NativeVideo {
    share: std::sync::Mutex<Option<vector_sdk::voice::VideoShare>>,
    frames: Option<vector_sdk::voice::VideoFrames>,
}

#[cfg(feature = "video")]
#[pymethods]
impl NativeVideo {
    /// Send one picture (RGBA by default, or "i420"). False once stopped.
    #[pyo3(signature = (picture, format = "rgba"))]
    fn push(&self, picture: &[u8], format: &str) -> PyResult<bool> {
        let _rt = crate::rt();
        let f = self.frames.as_ref().ok_or_else(|| pyo3::exceptions::PyTypeError::new_err("only a camera from start_camera takes pictures"))?;
        Ok(if format == "i420" { f.push_i420(picture) } else { f.push_rgba(picture) })
    }
    #[getter]
    fn ended(&self) -> bool {
        let _rt = crate::rt();
        self.share.lock().unwrap().as_ref().map_or(true, |s| s.ended())
    }
    #[getter]
    fn frames_sent(&self) -> u32 {
        let _rt = crate::rt();
        self.share.lock().unwrap().as_ref().map_or(0, |s| s.frames_sent())
    }
    fn stop(&self) {
        let _rt = crate::rt();
        self.share.lock().unwrap().take();
    }
}

#[cfg(feature = "video")]
fn video_kind(screen: bool) -> vector_sdk::voice::VideoKind {
    if screen { vector_sdk::voice::VideoKind::Screen } else { vector_sdk::voice::VideoKind::Camera }
}

/// One 20 ms frame one speaker said.
#[pyclass(module = "vector._native")]
#[derive(Clone)]
pub struct NativeSpeech {
    inner: Speech,
}

#[pymethods]
impl NativeSpeech {
    #[getter]
    fn npub(&self) -> Option<String> {
        self.inner.npub.clone()
    }
    #[getter]
    fn pcm(&self) -> Bytes {
        Bytes(pcm_to_bytes(&self.inner.pcm))
    }
    #[getter]
    fn samples(&self) -> usize {
        self.inner.pcm.len()
    }
}

#[pymethods]
impl NativeVoiceCall {
    #[getter]
    fn channel_id(&self) -> String {
        let _rt = crate::rt();
        self.call.channel_id().to_string()
    }

    /// The next frame anyone said, or `None` when the call ends.
    fn listen<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let call = self.call.clone();
        fut!(py, Ok(call.listen().await.map(|s| NativeSpeech { inner: s })))
    }

    /// Queue PCM to play. False once the call has ended.
    fn say(&self, pcm: &[u8]) -> bool {
        let _rt = crate::rt();
        let pcm = bytes_to_pcm(pcm);
        self.visualize(&pcm, 1);
        self.call.say(&pcm)
    }

    fn say_and_wait<'py>(&self, py: Python<'py>, pcm: &[u8]) -> PyResult<Bound<'py, PyAny>> {
        let call = self.call.clone();
        let pcm = bytes_to_pcm(pcm);
        self.visualize(&pcm, 1);
        fut!(py, Ok(call.say_and_wait(&pcm).await))
    }

    fn finished<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        let call = self.call.clone();
        fut!(py, Ok(call.finished().await))
    }

    fn ended(&self) -> bool {
        let _rt = crate::rt();
        self.call.ended()
    }

    /// Seconds of audio still queued.
    fn queued(&self) -> f64 {
        let _rt = crate::rt();
        self.call.queued().as_secs_f64()
    }

    /// Drop whatever is queued (stop talking now).
    fn hush(&self) {
        let _rt = crate::rt();
        self.call.hush();
        #[cfg(feature = "video")]
        if let Some(live) = self.visualizer.lock().unwrap().as_ref() {
            live.hush();
        }
    }

    /// Show a MilkDrop-style visualizer as the camera (or the screen); what the call says drives it.
    #[cfg(feature = "video")]
    #[pyo3(signature = (width = 640, height = 360, preset = None, screen = false))]
    fn start_visualizer<'py>(&self, py: Python<'py>, width: u32, height: u32, preset: Option<String>, screen: bool) -> PyResult<Bound<'py, PyAny>> {
        let (call, slot) = (self.call.clone(), self.visualizer.clone());
        fut!(py, {
            slot.lock().unwrap().take();
            let kind = if screen { vector_sdk::voice::VideoKind::Screen } else { vector_sdk::voice::VideoKind::Camera };
            let live = vector_milkdrop::sdk::Live::start_as(call, width, height, kind).await.map_err(err)?;
            if let Some(p) = preset {
                pick_preset(&live, &p)?;
            }
            let name = live.preset_name();
            *slot.lock().unwrap() = Some(live);
            Ok(name)
        })
    }

    /// Morph the visualizer: `preset` by name or number, or `step` "next" / "previous". Returns its name.
    #[cfg(feature = "video")]
    #[pyo3(signature = (preset = None, step = None))]
    fn visualizer_preset(&self, preset: Option<String>, step: Option<String>) -> PyResult<&'static str> {
        let _rt = crate::rt();
        let slot = self.visualizer.lock().unwrap();
        let live = slot.as_ref().ok_or_else(|| pyo3::exceptions::PyRuntimeError::new_err("no visualizer: start_visualizer() first"))?;
        match (preset, step.as_deref()) {
            (Some(p), _) => pick_preset(live, &p)?,
            (None, Some("next")) => live.next_preset(),
            (None, Some(_)) => live.prev_preset(),
            _ => {}
        }
        Ok(live.preset_name())
    }

    #[cfg(feature = "video")]
    fn stop_visualizer(&self) {
        let _rt = crate::rt();
        self.visualizer.lock().unwrap().take();
    }

    fn connected(&self) -> usize {
        let _rt = crate::rt();
        self.call.connected()
    }

    fn moved_to(&self) -> Option<String> {
        let _rt = crate::rt();
        self.call.moved_to()
    }

    fn state(&self) -> Option<Json> {
        let _rt = crate::rt();
        self.call.state().map(|s| json_of(&s))
    }

    /// Send `source` as the camera (or the screen): a file, a stream URL, or an X display like ":99".
    #[cfg(feature = "video")]
    #[pyo3(signature = (source, screen = false, r#loop = false, audio = None))]
    fn play_video<'py>(&self, py: Python<'py>, source: String, screen: bool, r#loop: bool, audio: Option<bool>) -> PyResult<Bound<'py, PyAny>> {
        use vector_sdk::voice::VideoSource;
        let call = self.call.clone();
        let file = !source.starts_with(':') && !source.contains("://");
        let mut src = if file && r#loop { VideoSource::file(source, true) } else { VideoSource::parse(&source) };
        if let Some(on) = audio {
            src = src.with_audio(on);
        }
        fut!(py, {
            let share = call.share_as(src, video_kind(screen)).await.map_err(err)?;
            Ok(NativeVideo { share: std::sync::Mutex::new(Some(share)), frames: None })
        })
    }

    /// A camera the program draws: push each picture to the returned video.
    #[cfg(feature = "video")]
    #[pyo3(signature = (width, height, screen = false))]
    fn start_camera<'py>(&self, py: Python<'py>, width: u32, height: u32, screen: bool) -> PyResult<Bound<'py, PyAny>> {
        let call = self.call.clone();
        fut!(py, {
            let (share, frames) = call.share_frames_as(width, height, video_kind(screen)).await.map_err(err)?;
            Ok(NativeVideo { share: std::sync::Mutex::new(Some(share)), frames: Some(frames) })
        })
    }

    /// Queue 48 kHz stereo PCM, interleaved left then right (returns at once).
    fn say_stereo(&self, pcm: &[u8]) -> bool {
        let _rt = crate::rt();
        let pcm = bytes_to_pcm(pcm);
        self.visualize(&pcm, 2);
        self.call.say_stereo(&pcm)
    }

    fn say_stereo_and_wait<'py>(&self, py: Python<'py>, pcm: &[u8]) -> PyResult<Bound<'py, PyAny>> {
        let (call, pcm) = (self.call.clone(), bytes_to_pcm(pcm));
        self.visualize(&pcm, 2);
        fut!(py, Ok(call.say_stereo_and_wait(&pcm).await))
    }

    /// Set the Opus bitrate in kbit/s (clamped to 8..=320); returns the rate set.
    fn set_bitrate(&self, kbps: u32) -> u32 {
        let _rt = crate::rt();
        self.call.set_bitrate(kbps)
    }

    #[getter]
    fn bitrate(&self) -> u32 {
        let _rt = crate::rt();
        self.call.bitrate()
    }

    fn set_muted(&self, on: bool) -> PyResult<()> {
        let _rt = crate::rt();
        self.call.set_muted(on).map_err(err)
    }

    fn set_deafened(&self, on: bool) -> PyResult<()> {
        let _rt = crate::rt();
        self.call.set_deafened(on).map_err(err)
    }

    fn leave<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        #[cfg(feature = "video")]
        self.visualizer.lock().unwrap().take();
        let call = self.call.clone();
        fut!(py, {
            call.hush();
            if !call.ended() {
                vector_sdk::vector_core::calls::voice::leave_channel(call.channel_id()).await;
            }
            Ok(())
        })
    }
}

fn utterance_py(u: Utterance) -> (Option<String>, Bytes) {
    (u.npub, Bytes(pcm_to_bytes(&u.pcm)))
}

/// Cuts a call's frames into what each person said, one clip per pause.
#[pyclass(module = "vector._native")]
pub struct NativeUtterances {
    inner: std::sync::Mutex<Utterances>,
}

#[pymethods]
impl NativeUtterances {
    #[new]
    #[pyo3(signature = (pause=None, quiet_below=None, longest=None))]
    fn new(pause: Option<f64>, quiet_below: Option<f32>, longest: Option<f64>) -> Self {
        let mut u = Utterances::new();
        if let Some(p) = pause {
            u = u.pause(std::time::Duration::from_secs_f64(p));
        }
        if let Some(q) = quiet_below {
            u = u.quiet_below(q);
        }
        if let Some(l) = longest {
            u = u.longest(std::time::Duration::from_secs_f64(l));
        }
        NativeUtterances { inner: std::sync::Mutex::new(u) }
    }

    /// Feed a frame; returns `(npub, pcm)` when someone finished a sentence.
    fn push(&self, speech: &NativeSpeech) -> Option<(Option<String>, Bytes)> {
        let _rt = crate::rt();
        self.inner.lock().unwrap().push(speech.inner.clone()).map(utterance_py)
    }

    fn flush(&self) -> Vec<(Option<String>, Bytes)> {
        let _rt = crate::rt();
        self.inner.lock().unwrap().flush().into_iter().map(utterance_py).collect()
    }
}

/// A sine tone as PCM bytes (handy for testing a call).
#[pyfunction]
pub fn tone(hz: f32, ms: u32) -> Bytes {
    Bytes(pcm_to_bytes(&vector_sdk::voice::tone(hz, ms)))
}

/// Loudness of a PCM buffer, 0.0–1.0.
#[pyfunction]
pub fn level(pcm: &[u8]) -> f32 {
    vector_sdk::voice::level(&bytes_to_pcm(pcm))
}

/// Decode any audio file ffmpeg can read into call-ready PCM bytes (needs `ffmpeg` on PATH).
#[pyfunction]
pub fn decode_with_ffmpeg(py: Python<'_>, path: String) -> PyResult<Bound<'_, PyAny>> {
    fut!(py, vector_sdk::voice::decode_with_ffmpeg(path).await.map(|p| Bytes(pcm_to_bytes(&p))).map_err(err))
}

/// Decode any audio file ffmpeg can read into 48 kHz stereo PCM bytes, interleaved.
#[pyfunction]
pub fn decode_stereo_with_ffmpeg(py: Python<'_>, path: String) -> PyResult<Bound<'_, PyAny>> {
    fut!(py, vector_sdk::voice::decode_stereo_with_ffmpeg(path).await.map(|p| Bytes(pcm_to_bytes(&p))).map_err(err))
}

pub const SAMPLE_RATE: u32 = vector_sdk::voice::SAMPLE_RATE;
pub const FRAME: usize = vector_sdk::voice::FRAME;

/// Speech-to-text with whisper.cpp (the `whisper` build feature).
#[cfg(feature = "whisper")]
#[pyclass(module = "vector._native")]
pub struct NativeTranscriber {
    inner: Arc<vector_sdk::voice::Transcriber>,
}

#[cfg(feature = "whisper")]
#[pymethods]
impl NativeTranscriber {
    #[new]
    #[pyo3(signature = (model, language=None))]
    fn new(model: String, language: Option<String>) -> PyResult<Self> {
        let mut t = vector_sdk::voice::Transcriber::load(model).map_err(err)?;
        if let Some(l) = language {
            t = t.language(&l);
        }
        Ok(NativeTranscriber { inner: Arc::new(t) })
    }

    fn transcribe<'py>(&self, py: Python<'py>, pcm: &[u8]) -> PyResult<Bound<'py, PyAny>> {
        let t = self.inner.clone();
        let pcm = bytes_to_pcm(pcm);
        fut!(py, t.transcribe(&pcm).await.map_err(err))
    }
}
