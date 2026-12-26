use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::contracts::{AudioEvent, EnemyKind, GamePhase, WeaponKind};

use unbound_engine::audio::AudioBackend;
use unbound_engine::audio::AudioMixerState;
use unbound_engine::audio::output::AudioOutputHandle;
use unbound_engine::audio::synth::{Envelope, ProceduralSynth, SfxPatch, SfxVoiceSpec, Waveform};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SfxChannel {
    Weapon,
    Combat,
    Pickup,
    Ui,
    Fanfare,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RoutedSfx {
    pub channel: SfxChannel,
    pub min_interval_secs: f32,
    pub priority: u8,
    pub patch: SfxPatch,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct AudioEventRouter;

impl AudioEventRouter {
    #[must_use]
    pub fn route(event: AudioEvent) -> RoutedSfx {
        match event {
            AudioEvent::WeaponFired { weapon } => route_weapon_fired(weapon),
            AudioEvent::EnemyHit { critical } => route_enemy_hit(critical),
            AudioEvent::EnemyDefeated { kind } => route_enemy_defeated(kind),
            AudioEvent::PlayerDamaged { amount } => route_player_damaged(amount),
            AudioEvent::XpCollected => RoutedSfx {
                channel: SfxChannel::Pickup,
                min_interval_secs: 0.03,
                priority: 2,
                patch: SfxPatch {
                    name: "xp_collected",
                    voices: vec![SfxVoiceSpec {
                        waveform: Waveform::Triangle,
                        start_freq_hz: 660.0,
                        end_freq_hz: 990.0,
                        delay_secs: 0.0,
                        duration_secs: 0.07,
                        gain: 0.45,
                        envelope: Envelope::chime(0.004, 0.04),
                    }],
                },
            },
            AudioEvent::LevelUp => RoutedSfx {
                channel: SfxChannel::Fanfare,
                min_interval_secs: 0.15,
                priority: 9,
                patch: SfxPatch {
                    name: "level_up",
                    voices: vec![
                        SfxVoiceSpec {
                            waveform: Waveform::Triangle,
                            start_freq_hz: 523.25,
                            end_freq_hz: 523.25,
                            delay_secs: 0.0,
                            duration_secs: 0.11,
                            gain: 0.55,
                            envelope: Envelope::chime(0.005, 0.05),
                        },
                        SfxVoiceSpec {
                            waveform: Waveform::Triangle,
                            start_freq_hz: 659.25,
                            end_freq_hz: 659.25,
                            delay_secs: 0.07,
                            duration_secs: 0.12,
                            gain: 0.55,
                            envelope: Envelope::chime(0.005, 0.06),
                        },
                        SfxVoiceSpec {
                            waveform: Waveform::Sine,
                            start_freq_hz: 783.99,
                            end_freq_hz: 1046.5,
                            delay_secs: 0.14,
                            duration_secs: 0.22,
                            gain: 0.65,
                            envelope: Envelope::chime(0.008, 0.12),
                        },
                    ],
                },
            },
            AudioEvent::UiConfirm => RoutedSfx {
                channel: SfxChannel::Ui,
                min_interval_secs: 0.02,
                priority: 6,
                patch: SfxPatch {
                    name: "ui_confirm",
                    voices: vec![SfxVoiceSpec {
                        waveform: Waveform::Square,
                        start_freq_hz: 580.0,
                        end_freq_hz: 740.0,
                        delay_secs: 0.0,
                        duration_secs: 0.055,
                        gain: 0.35,
                        envelope: Envelope::percussive(0.003, 0.03),
                    }],
                },
            },
            AudioEvent::PhaseChanged { phase } => route_phase_changed(phase),
        }
    }
}

fn route_weapon_fired(weapon: WeaponKind) -> RoutedSfx {
    let (name, waveform, start_hz, end_hz, duration_secs, gain) = match weapon {
        WeaponKind::ArcBolt => (
            "weapon_arc_bolt",
            Waveform::Square,
            880.0,
            320.0,
            0.08,
            0.38,
        ),
        WeaponKind::OrbitBlade => (
            "weapon_orbit_blade",
            Waveform::Triangle,
            420.0,
            640.0,
            0.09,
            0.34,
        ),
        WeaponKind::PulseNova => ("weapon_pulse_nova", Waveform::Sine, 240.0, 72.0, 0.18, 0.55),
        WeaponKind::PiercingLance => (
            "weapon_piercing_lance",
            Waveform::Sawtooth,
            1_120.0,
            440.0,
            0.11,
            0.40,
        ),
        WeaponKind::MeteorOrb => (
            "weapon_meteor_orb",
            Waveform::Noise,
            320.0,
            90.0,
            0.20,
            0.52,
        ),
    };

    RoutedSfx {
        channel: SfxChannel::Weapon,
        min_interval_secs: 0.04,
        priority: 3,
        patch: SfxPatch {
            name,
            voices: vec![SfxVoiceSpec {
                waveform,
                start_freq_hz: start_hz,
                end_freq_hz: end_hz,
                delay_secs: 0.0,
                duration_secs,
                gain,
                envelope: Envelope::percussive(0.003, duration_secs * 0.6),
            }],
        },
    }
}

fn route_enemy_hit(critical: bool) -> RoutedSfx {
    if critical {
        RoutedSfx {
            channel: SfxChannel::Combat,
            min_interval_secs: 0.03,
            priority: 5,
            patch: SfxPatch {
                name: "enemy_hit_critical",
                voices: vec![
                    SfxVoiceSpec {
                        waveform: Waveform::Sawtooth,
                        start_freq_hz: 720.0,
                        end_freq_hz: 260.0,
                        delay_secs: 0.0,
                        duration_secs: 0.09,
                        gain: 0.48,
                        envelope: Envelope::percussive(0.002, 0.05),
                    },
                    SfxVoiceSpec {
                        waveform: Waveform::Noise,
                        start_freq_hz: 1_200.0,
                        end_freq_hz: 400.0,
                        delay_secs: 0.0,
                        duration_secs: 0.06,
                        gain: 0.28,
                        envelope: Envelope::percussive(0.001, 0.04),
                    },
                ],
            },
        }
    } else {
        RoutedSfx {
            channel: SfxChannel::Combat,
            min_interval_secs: 0.025,
            priority: 2,
            patch: SfxPatch {
                name: "enemy_hit",
                voices: vec![SfxVoiceSpec {
                    waveform: Waveform::Noise,
                    start_freq_hz: 540.0,
                    end_freq_hz: 180.0,
                    delay_secs: 0.0,
                    duration_secs: 0.05,
                    gain: 0.30,
                    envelope: Envelope::percussive(0.002, 0.03),
                }],
            },
        }
    }
}

fn route_enemy_defeated(kind: EnemyKind) -> RoutedSfx {
    if kind == EnemyKind::Boss {
        return RoutedSfx {
            channel: SfxChannel::Fanfare,
            min_interval_secs: 0.2,
            priority: 10,
            patch: SfxPatch {
                name: "boss_defeated",
                voices: vec![
                    SfxVoiceSpec {
                        waveform: Waveform::Sawtooth,
                        start_freq_hz: 160.0,
                        end_freq_hz: 42.0,
                        delay_secs: 0.0,
                        duration_secs: 0.36,
                        gain: 0.65,
                        envelope: Envelope::percussive(0.006, 0.22),
                    },
                    SfxVoiceSpec {
                        waveform: Waveform::Noise,
                        start_freq_hz: 480.0,
                        end_freq_hz: 80.0,
                        delay_secs: 0.02,
                        duration_secs: 0.30,
                        gain: 0.45,
                        envelope: Envelope::percussive(0.004, 0.20),
                    },
                ],
            },
        };
    }

    let (name, start_hz, end_hz) = match kind {
        EnemyKind::Swarmer => ("enemy_defeated_swarmer", 340.0, 120.0),
        EnemyKind::Sprinter => ("enemy_defeated_sprinter", 460.0, 150.0),
        EnemyKind::Brute => ("enemy_defeated_brute", 210.0, 68.0),
        EnemyKind::Spitter => ("enemy_defeated_spitter", 390.0, 140.0),
        EnemyKind::Boss => ("boss_defeated", 160.0, 42.0),
    };

    RoutedSfx {
        channel: SfxChannel::Combat,
        min_interval_secs: 0.04,
        priority: 4,
        patch: SfxPatch {
            name,
            voices: vec![SfxVoiceSpec {
                waveform: Waveform::Square,
                start_freq_hz: start_hz,
                end_freq_hz: end_hz,
                delay_secs: 0.0,
                duration_secs: 0.10,
                gain: 0.38,
                envelope: Envelope::percussive(0.003, 0.06),
            }],
        },
    }
}

fn route_player_damaged(amount: f32) -> RoutedSfx {
    let severity = if amount.is_finite() {
        (amount / 40.0).clamp(0.25, 1.0)
    } else {
        0.5
    };
    RoutedSfx {
        channel: SfxChannel::Combat,
        min_interval_secs: 0.08,
        priority: 8,
        patch: SfxPatch {
            name: "player_damaged",
            voices: vec![
                SfxVoiceSpec {
                    waveform: Waveform::Sawtooth,
                    start_freq_hz: 190.0,
                    end_freq_hz: 75.0,
                    delay_secs: 0.0,
                    duration_secs: 0.14,
                    gain: 0.45 + 0.35 * severity,
                    envelope: Envelope::percussive(0.004, 0.09),
                },
                SfxVoiceSpec {
                    waveform: Waveform::Noise,
                    start_freq_hz: 300.0,
                    end_freq_hz: 90.0,
                    delay_secs: 0.0,
                    duration_secs: 0.08,
                    gain: 0.25 * severity,
                    envelope: Envelope::percussive(0.002, 0.05),
                },
            ],
        },
    }
}

fn route_phase_changed(phase: GamePhase) -> RoutedSfx {
    match phase {
        GamePhase::Victory => RoutedSfx {
            channel: SfxChannel::Fanfare,
            min_interval_secs: 0.25,
            priority: 10,
            patch: SfxPatch {
                name: "phase_victory",
                voices: vec![
                    SfxVoiceSpec {
                        waveform: Waveform::Sine,
                        start_freq_hz: 523.25,
                        end_freq_hz: 523.25,
                        delay_secs: 0.0,
                        duration_secs: 0.12,
                        gain: 0.55,
                        envelope: Envelope::chime(0.006, 0.06),
                    },
                    SfxVoiceSpec {
                        waveform: Waveform::Sine,
                        start_freq_hz: 659.25,
                        end_freq_hz: 659.25,
                        delay_secs: 0.10,
                        duration_secs: 0.14,
                        gain: 0.55,
                        envelope: Envelope::chime(0.006, 0.07),
                    },
                    SfxVoiceSpec {
                        waveform: Waveform::Triangle,
                        start_freq_hz: 783.99,
                        end_freq_hz: 1_046.5,
                        delay_secs: 0.20,
                        duration_secs: 0.26,
                        gain: 0.65,
                        envelope: Envelope::chime(0.008, 0.14),
                    },
                ],
            },
        },
        GamePhase::Defeat => RoutedSfx {
            channel: SfxChannel::Fanfare,
            min_interval_secs: 0.25,
            priority: 10,
            patch: SfxPatch {
                name: "phase_defeat",
                voices: vec![
                    SfxVoiceSpec {
                        waveform: Waveform::Sawtooth,
                        start_freq_hz: 293.66,
                        end_freq_hz: 220.0,
                        delay_secs: 0.0,
                        duration_secs: 0.18,
                        gain: 0.50,
                        envelope: Envelope::chime(0.008, 0.10),
                    },
                    SfxVoiceSpec {
                        waveform: Waveform::Sawtooth,
                        start_freq_hz: 207.65,
                        end_freq_hz: 130.81,
                        delay_secs: 0.16,
                        duration_secs: 0.28,
                        gain: 0.55,
                        envelope: Envelope::chime(0.01, 0.16),
                    },
                ],
            },
        },
        GamePhase::Title | GamePhase::Playing | GamePhase::LevelUp | GamePhase::Paused => {
            RoutedSfx {
                channel: SfxChannel::Ui,
                min_interval_secs: 0.05,
                priority: 5,
                patch: SfxPatch {
                    name: "phase_transition",
                    voices: vec![SfxVoiceSpec {
                        waveform: Waveform::Sine,
                        start_freq_hz: 440.0,
                        end_freq_hz: 520.0,
                        delay_secs: 0.0,
                        duration_secs: 0.08,
                        gain: 0.35,
                        envelope: Envelope::chime(0.004, 0.04),
                    }],
                },
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SynthesizedCue {
    pub event: AudioEvent,
    pub channel: SfxChannel,
    pub patch_name: &'static str,
    pub gain: f32,
    pub pcm_samples: Vec<f32>,
}

#[derive(Debug)]
pub struct ProceduralAudioBackend {
    synth: ProceduralSynth,
    silent_degraded: bool,
    max_rendered_cues: usize,
    rendered_cues: Vec<SynthesizedCue>,
    dropped_events: u64,
    output: AudioOutputHandle,
    last_output_played_at: HashMap<&'static str, Instant>,
}

impl Default for ProceduralAudioBackend {
    fn default() -> Self {
        Self::new_headless_silent()
    }
}

impl ProceduralAudioBackend {
    #[must_use]
    pub fn new_headless_silent() -> Self {
        Self {
            synth: ProceduralSynth::new(unbound_engine::audio::DEFAULT_SAMPLE_RATE_HZ),
            silent_degraded: true,
            max_rendered_cues: 64,
            rendered_cues: Vec::new(),
            dropped_events: 0,
            output: AudioOutputHandle::none(),
            last_output_played_at: HashMap::new(),
        }
    }

    #[must_use]
    pub fn new_synthesizing(sample_rate_hz: u32) -> Self {
        Self {
            synth: ProceduralSynth::new(sample_rate_hz),
            silent_degraded: false,
            max_rendered_cues: 64,
            rendered_cues: Vec::new(),
            dropped_events: 0,
            output: AudioOutputHandle::none(),
            last_output_played_at: HashMap::new(),
        }
    }

    #[must_use]
    pub fn new_live_output(fallback_sample_rate_hz: u32) -> Self {
        let output = AudioOutputHandle::try_open_default();
        let sample_rate_hz = output
            .device_sample_rate_hz()
            .unwrap_or(fallback_sample_rate_hz);
        Self {
            synth: ProceduralSynth::new(sample_rate_hz),
            silent_degraded: false,
            max_rendered_cues: 64,
            rendered_cues: Vec::new(),
            dropped_events: 0,
            output,
            last_output_played_at: HashMap::new(),
        }
    }

    #[must_use]
    pub const fn is_silent_degraded(&self) -> bool {
        self.silent_degraded
    }

    #[must_use]
    pub fn has_live_output(&self) -> bool {
        self.output.is_active()
    }

    #[must_use]
    pub const fn sample_rate_hz(&self) -> u32 {
        self.synth.sample_rate_hz()
    }

    #[must_use]
    pub fn rendered_cues(&self) -> &[SynthesizedCue] {
        &self.rendered_cues
    }

    #[must_use]
    pub const fn dropped_events(&self) -> u64 {
        self.dropped_events
    }

    pub fn drain_cues(&mut self) -> Vec<SynthesizedCue> {
        let mut out = Vec::with_capacity(self.rendered_cues.len());
        out.append(&mut self.rendered_cues);
        out
    }
}

impl AudioBackend<AudioEvent> for ProceduralAudioBackend {
    fn play_events(&mut self, events: &[AudioEvent], mixer: &AudioMixerState) {
        let gain = mixer.effective_sfx_gain();
        let now = Instant::now();
        let sample_rate_hz = self.synth.sample_rate_hz();
        for &event in events {
            let routed = AudioEventRouter::route(event);
            let pcm_samples = if self.silent_degraded || gain <= 0.0 {
                Vec::new()
            } else {
                self.synth.render_patch(&routed.patch, gain)
            };

            if self.output.is_active() && !pcm_samples.is_empty() {
                let min_interval = Duration::from_secs_f32(routed.min_interval_secs.max(0.0));
                let should_emit = self
                    .last_output_played_at
                    .get(routed.patch.name)
                    .is_none_or(|prev| now.saturating_duration_since(*prev) >= min_interval);
                if should_emit {
                    self.last_output_played_at.insert(routed.patch.name, now);
                    self.output
                        .push_pcm(pcm_samples.clone(), sample_rate_hz, routed.priority);
                }
            }

            if self.rendered_cues.len() >= self.max_rendered_cues {
                self.rendered_cues.remove(0);
                self.dropped_events = self.dropped_events.saturating_add(1);
            }

            self.rendered_cues.push(SynthesizedCue {
                event,
                channel: routed.channel,
                patch_name: routed.patch.name,
                gain,
                pcm_samples,
            });
        }
    }
}
