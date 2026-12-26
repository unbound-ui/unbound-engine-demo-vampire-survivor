pub mod router;

pub use router::{AudioEventRouter, ProceduralAudioBackend, RoutedSfx, SfxChannel, SynthesizedCue};
pub use unbound_engine::audio::{
    AudioBackend, AudioEngine, AudioMixEngine, AudioMixerState, AudioOutputHandle,
    DEFAULT_SAMPLE_RATE_HZ, Envelope, MAX_CONCURRENT_VOICES, NullAudioBackend, ProceduralSynth,
    SfxPatch, SfxVoiceSpec, Waveform, is_headless_ci_environment,
};

use crate::contracts::AudioEvent;

pub type SurvivorAudioEngine = AudioEngine<AudioEvent, ProceduralAudioBackend>;

#[must_use]
pub fn headless_procedural_audio() -> SurvivorAudioEngine {
    AudioEngine::new(ProceduralAudioBackend::new_headless_silent())
}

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
