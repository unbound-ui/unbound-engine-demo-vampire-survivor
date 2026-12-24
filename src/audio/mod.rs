//! Survivor-like 音频事件路由与程序化音效引擎装配模块。

pub mod router;

pub use router::{AudioEventRouter, ProceduralAudioBackend, RoutedSfx, SfxChannel, SynthesizedCue};
pub use unbound_engine::audio::{
    AudioBackend, AudioEngine, AudioMixEngine, AudioMixerState, AudioOutputHandle,
    DEFAULT_SAMPLE_RATE_HZ, Envelope, MAX_CONCURRENT_VOICES, NullAudioBackend, ProceduralSynth,
    SfxPatch, SfxVoiceSpec, Waveform, is_headless_ci_environment,
};

use crate::contracts::AudioEvent;

/// Survivor Demo 默认使用的程序化音频引擎类型别名。
pub type SurvivorAudioEngine = AudioEngine<AudioEvent, ProceduralAudioBackend>;

/// 创建纯 CPU 无头静默降级的程序化音频引擎（供测试与无头环境使用）。
#[must_use]
pub fn headless_procedural_audio() -> SurvivorAudioEngine {
    AudioEngine::new(ProceduralAudioBackend::new_headless_silent())
}

/// 根据运行环境自动探测并创建程序化音频引擎（桌面启用实时播放，无头 CI 自动降级）。
#[must_use]
pub fn auto_detect_procedural_audio() -> SurvivorAudioEngine {
    if is_headless_ci_environment() {
        AudioEngine::new(ProceduralAudioBackend::new_headless_silent())
    } else {
        AudioEngine::new(ProceduralAudioBackend::new_live_output(
            DEFAULT_SAMPLE_RATE_HZ,
        ))
    }
}
