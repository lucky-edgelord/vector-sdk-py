//! `vector._native`: PyO3 bindings for the Vector messenger Rust SDK (`vector_sdk`).
//!
//! This module is an implementation detail; use the `vector` Python package, which wraps it in
//! a discord.py-style API.

use pyo3::prelude::*;

mod blossom;
mod bot;
mod convert;
#[cfg(feature = "voice")]
mod voice;

/// Enter the SDK's Tokio runtime. Plain (non-async) methods run on Python's own thread, and much
/// of the SDK (ending a video share, publishing a setting) spawns tasks, which needs the runtime.
pub(crate) fn rt() -> tokio::runtime::EnterGuard<'static> {
    pyo3_async_runtimes::tokio::get_runtime().enter()
}
#[cfg(feature = "xdc")]
mod xdc;

#[pymodule]
fn _native(m: &Bound<'_, PyModule>) -> PyResult<()> {
    let py = m.py();
    m.add("__sdk_version__", "0.12.0")?;
    m.add_class::<bot::NativeBot>()?;

    m.add("VectorException", py.get_type::<convert::VectorException>())?;
    m.add("NotPermitted", py.get_type::<convert::NotPermitted>())?;
    m.add("NotFound", py.get_type::<convert::NotFound>())?;
    m.add("NotInitialized", py.get_type::<convert::NotInitialized>())?;
    m.add("NetworkError", py.get_type::<convert::NetworkError>())?;

    #[cfg(feature = "xdc")]
    {
        m.add_class::<xdc::NativeXdcSession>()?;
        m.add_function(wrap_pyfunction!(xdc::allow_outside_transport, m)?)?;
    }

    #[cfg(feature = "voice")]
    {
        m.add_class::<voice::NativeVoiceCall>()?;
        m.add_class::<voice::NativeSpeech>()?;
        m.add_class::<voice::NativeUtterances>()?;
        #[cfg(feature = "video")]
        m.add_class::<voice::NativeVideo>()?;
        #[cfg(feature = "video")]
        m.add_function(wrap_pyfunction!(voice::visualizer_presets, m)?)?;
        m.add_function(wrap_pyfunction!(voice::tone, m)?)?;
        m.add_function(wrap_pyfunction!(voice::level, m)?)?;
        m.add_function(wrap_pyfunction!(voice::decode_with_ffmpeg, m)?)?;
        m.add_function(wrap_pyfunction!(voice::decode_stereo_with_ffmpeg, m)?)?;
        m.add("MAX_KBPS", vector_sdk::voice::MAX_KBPS)?;
        m.add("DEFAULT_KBPS", vector_sdk::voice::DEFAULT_KBPS)?;
        m.add("SAMPLE_RATE", voice::SAMPLE_RATE)?;
        m.add("FRAME", voice::FRAME)?;
        #[cfg(feature = "whisper")]
        m.add_class::<voice::NativeTranscriber>()?;
    }
    Ok(())
}
