//! What is heard of the bench: the buzzers.
//!
//! The bench tells, a picture at a time, which buzzers sound, at what note
//! and how loud. Each is a square wave, as a buzzer driven by a pin gives.
//! On a desktop the waves are made here, sample by sample, and handed to the
//! sound card; in a browser they are oscillators of its own.

use crate::{
    bars::{Bar, OnBar},
    feature::{Action, Feature, Section, Sign},
    panels::speaker,
    text::tr,
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("sound")
    .actions(ACTIONS)
    .shows(&[("the sound", |app| !app.muted)])
    // What is heard of the bench, beside what is seen of it.
    // It never leaves: who wants silence wants it at once.
    .bar(&[OnBar::new("sound", Bar::Views, 32)
        .called(|app| {
            if app.muted {
                tr("Turn the sound on", "Ligar o som")
            } else {
                tr("Turn the sound off", "Desligar o som")
            }
        })
        .signed(|app| {
            if app.muted {
                Sign::Drawn(|painter, at, ink| speaker(painter, at, ink, true))
            } else {
                Sign::Drawn(|painter, at, ink| speaker(painter, at, ink, false))
            }
        })]);

const ACTIONS: &[Action] = &[Action::new(
    "sound",
    Section::Bench,
    ["Sound of the bench", "Som da bancada"],
    "mute unmute volume audio buzzer hear silenciar mudo ouvir ligar desligar",
    Sign::Drawn(|painter, at, ink| speaker(painter, at, ink, false)),
    |app, _| app.muted = !app.muted,
)
.on(|app| !app.muted)
.at(50)];

/// A buzzer that sounds: its note, and how loud, from 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Voice {
    /// In hertz.
    pub(crate) hertz: f32,
    /// From 0, silence, to 1.
    pub(crate) level: f32,
}

impl Voice {
    /// The note of a buzzer that beeps by itself, in hertz.
    pub(crate) const BEEP: f32 = 2_300.0;
}

/// How many buzzers are heard at once: the ones past that are left out.
const VOICES: usize = 4;
/// How loud one buzzer at its loudest is, of all a speaker gives.
const VOLUME: f32 = 0.15;
/// How long a voice takes to come and to go, in seconds: at once, it clicks.
const GLIDE: f32 = 0.004;

/// One of the voices that can sound: its note, and how loud it should be.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Slot {
    hertz: f32,
    wanted: f32,
}

/// Which voice sounds where. A buzzer that goes on sounding keeps its place,
/// so its wave goes on unbroken while others come and go.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Slots([Slot; VOICES]);

impl Slots {
    fn assign(&mut self, voices: &[Voice]) {
        let mut wanted = [None; VOICES];
        let mut waiting = Vec::new();
        for voice in voices {
            let same = |(n, slot): (usize, &Slot)| {
                let near = (slot.hertz - voice.hertz).abs() <= voice.hertz * 0.005;
                (near && slot.wanted > 0.0 && wanted[n].is_none()).then_some(n)
            };
            match self.0.iter().enumerate().find_map(same) {
                Some(n) => wanted[n] = Some(*voice),
                None => waiting.push(*voice),
            }
        }
        // The new ones take the places nothing sounds in.
        for voice in waiting {
            let free = (0..VOICES).find(|n| wanted[*n].is_none() && self.0[*n].wanted == 0.0);
            let free = free.or_else(|| (0..VOICES).find(|n| wanted[*n].is_none()));
            if let Some(n) = free {
                wanted[n] = Some(voice);
            }
        }
        for (slot, voice) in self.0.iter_mut().zip(wanted) {
            match voice {
                Some(voice) => {
                    *slot = Slot {
                        hertz: voice.hertz,
                        wanted: voice.level.clamp(0.0, 1.0),
                    }
                }
                None => slot.wanted = 0.0,
            }
        }
    }
}

/// Makes the samples: a square wave for each voice, with its corners
/// rounded by as much as the speaker can follow, so it does not whistle.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug)]
struct Synth {
    /// Samples a second.
    rate: f32,
    slots: Slots,
    /// How far along its turn each wave is, from 0 to 1, and how loud it is
    /// now.
    waves: [(f32, f32); VOICES],
}

#[cfg(not(target_arch = "wasm32"))]
impl Synth {
    fn new(rate: f32) -> Self {
        Self {
            rate,
            slots: Slots::default(),
            waves: [(0.0, 0.0); VOICES],
        }
    }

    fn set(&mut self, voices: &[Voice]) {
        self.slots.assign(voices);
    }

    /// The next samples, one after another.
    fn fill(&mut self, out: &mut [f32]) {
        // A corner of a square wave, smoothed over the sample it falls in.
        fn corner(at: f32, step: f32) -> f32 {
            if at < step {
                let t = at / step;
                2.0 * t - t * t - 1.0
            } else if at > 1.0 - step {
                let t = (at - 1.0) / step;
                t * t + 2.0 * t + 1.0
            } else {
                0.0
            }
        }
        let glide = 1.0 - (-1.0 / (GLIDE * self.rate)).exp();
        out.fill(0.0);
        for (slot, (at, loud)) in self.slots.0.iter().zip(&mut self.waves) {
            if slot.wanted == 0.0 && *loud < 1e-4 {
                (*at, *loud) = (0.0, 0.0);
                continue;
            }
            // Past half the samples a second there is no such note.
            let step = (slot.hertz / self.rate).clamp(0.0, 0.45);
            for sample in out.iter_mut() {
                *loud += (slot.wanted - *loud) * glide;
                let square = if *at < 0.5 { 1.0 } else { -1.0 };
                let wave = square + corner(*at, step) - corner((*at + 0.5).fract(), step);
                *sample += wave * *loud * VOLUME;
                *at = (*at + step).fract();
            }
        }
        for sample in out.iter_mut() {
            *sample = sample.clamp(-1.0, 1.0);
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod out {
    use std::{
        sync::{
            Arc, Mutex,
            atomic::{AtomicU64, Ordering},
        },
        time::{Duration, Instant},
    };

    use cpal::{
        FromSample, SampleFormat, SizedSample, StreamConfig,
        traits::{DeviceTrait, HostTrait, StreamTrait},
    };

    use super::{Synth, Voice};

    /// How long what the window said goes on sounding with nothing new said.
    /// A window that is not seen draws nothing, and time on its bench stands
    /// still: its last note is not to go on for as long as that lasts.
    const STALE: Duration = Duration::from_millis(300);

    /// What the window last said sounds, and when it said so.
    #[derive(Debug, Default)]
    pub(super) struct Told {
        voices: Vec<Voice>,
        at: Option<Instant>,
    }

    impl Told {
        pub(super) fn tell(&mut self, voices: &[Voice], now: Instant) {
            self.voices.clear();
            self.voices.extend_from_slice(voices);
            self.at = Some(now);
        }

        /// What sounds at this moment: nothing, if it was said too long ago.
        pub(super) fn sounding(&self, now: Instant) -> &[Voice] {
            let is_fresh = |at| now.saturating_duration_since(at) <= STALE;
            match self.at {
                Some(at) if is_fresh(at) => &self.voices,
                _ => &[],
            }
        }
    }

    /// The sound card of this machine, opened the first time something
    /// sounds. With none, or one that will not open, nothing is heard and
    /// nothing else changes.
    #[derive(Default)]
    pub(crate) struct Speaker {
        /// What sounds now, for the thread that makes the samples.
        pub(super) told: Arc<Mutex<Told>>,
        /// How many samples the sound card has asked for.
        pub(super) made: Arc<AtomicU64>,
        stream: Option<cpal::Stream>,
        /// It was tried, and there is none.
        is_missing: bool,
        /// Only a browser holds a sound back. A test says that one does.
        #[cfg(test)]
        pub(crate) is_held_back: bool,
    }

    impl std::fmt::Debug for Speaker {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.debug_struct("Speaker")
                .field("told", &self.told)
                .field("open", &self.stream.is_some())
                .field("missing", &self.is_missing)
                .field("made", &self.made.load(Ordering::Relaxed))
                .finish_non_exhaustive()
        }
    }

    impl Speaker {
        /// What sounds from now on: nothing, for silence.
        pub(crate) fn play(&mut self, voices: &[Voice]) {
            if let Ok(mut told) = self.told.lock() {
                told.tell(voices, Instant::now());
            }
            // A test makes no noise, and takes no sound card.
            let is_needed = !voices.is_empty() && self.stream.is_none() && !self.is_missing;
            if !is_needed || cfg!(test) {
                return;
            }
            self.stream = open(&self.told, &self.made);
            self.is_missing = self.stream.is_none();
        }

        /// Whether something is to be heard and is not, for want of a click.
        #[cfg(test)]
        pub(crate) fn is_held_back(&self) -> bool {
            self.is_held_back
        }

        /// What it was last told to play.
        #[cfg(test)]
        pub(crate) fn playing(&self) -> Vec<Voice> {
            self.told.lock().unwrap().voices.clone()
        }
    }

    pub(super) fn open(told: &Arc<Mutex<Told>>, made: &Arc<AtomicU64>) -> Option<cpal::Stream> {
        let device = cpal::default_host().default_output_device()?;
        let config = device.default_output_config().ok()?;
        let format = config.sample_format();
        let config = config.into();
        let (told, made) = (told.clone(), made.clone());
        let stream = match format {
            SampleFormat::F32 => stream::<f32>(&device, config, told, made),
            SampleFormat::I16 => stream::<i16>(&device, config, told, made),
            SampleFormat::U16 => stream::<u16>(&device, config, told, made),
            SampleFormat::I32 => stream::<i32>(&device, config, told, made),
            _ => None,
        }?;
        stream.play().ok()?;
        Some(stream)
    }

    fn stream<T: SizedSample + FromSample<f32>>(
        device: &cpal::Device,
        config: StreamConfig,
        told: Arc<Mutex<Told>>,
        made: Arc<AtomicU64>,
    ) -> Option<cpal::Stream> {
        let channels = usize::from(config.channels).max(1);
        #[allow(clippy::cast_precision_loss)]
        let mut synth = Synth::new(config.sample_rate as f32);
        let mut one = Vec::new();
        let fill = move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
            // Never waits for the window: it goes on with what it had.
            if let Ok(told) = told.try_lock() {
                synth.set(told.sounding(Instant::now()));
            }
            one.resize(data.len() / channels, 0.0);
            synth.fill(&mut one);
            made.fetch_add(one.len() as u64, Ordering::Relaxed);
            // The same from every speaker.
            for (frame, sample) in data.chunks_mut(channels).zip(&one) {
                frame.fill(T::from_sample(*sample));
            }
        };
        device.build_output_stream(config, fill, |_| {}, None).ok()
    }
}

#[cfg(target_arch = "wasm32")]
mod out {
    use wasm_bindgen::{JsCast, closure::Closure};
    use web_sys::{AudioContext, AudioContextState, GainNode, OscillatorNode, OscillatorType};

    use super::{GLIDE, Slots, VOICES, VOLUME, Voice};

    /// How many pictures in a row a sound is held back for, before it is said
    /// to be: one that may start takes a moment to.
    const HELD: u8 = 30;

    /// The sound of the browser, made the first time something sounds: a
    /// browser lets a page be heard only after a person has clicked on it.
    #[derive(Debug, Default)]
    pub(crate) struct Speaker {
        slots: Slots,
        nodes: Option<Nodes>,
        /// It was tried, and the browser has none.
        is_missing: bool,
        /// Whether something sounded when last told.
        was_heard: bool,
        /// For how many pictures something was to be heard, and was not.
        held: u8,
    }

    #[derive(Debug)]
    struct Nodes {
        context: AudioContext,
        voices: Vec<(OscillatorNode, GainNode)>,
    }

    impl Nodes {
        /// An oscillator for each voice, all silent, into the speakers.
        fn new() -> Option<Self> {
            let context = AudioContext::new().ok()?;
            let mut voices = Vec::new();
            for _ in 0..VOICES {
                let oscillator = context.create_oscillator().ok()?;
                oscillator.set_type(OscillatorType::Square);
                let gain = context.create_gain().ok()?;
                gain.gain().set_value(0.0);
                oscillator.connect_with_audio_node(&gain).ok()?;
                gain.connect_with_audio_node(&context.destination()).ok()?;
                oscillator.start().ok()?;
                voices.push((oscillator, gain));
            }
            // Some browsers start the sound only from inside a click or a
            // key: it is asked for again at each, for as long as the page is
            // there.
            let held = context.clone();
            let wake = Closure::<dyn FnMut()>::new(move || {
                if held.state() == AudioContextState::Suspended {
                    let _ = held.resume();
                }
            });
            let document = web_sys::window()?.document()?;
            for event in ["pointerdown", "keydown"] {
                let wake = wake.as_ref().unchecked_ref();
                document
                    .add_event_listener_with_callback(event, wake)
                    .ok()?;
            }
            wake.forget();
            // A page that is not seen draws nothing, and time on its bench
            // stands still: its last note is not to go on meanwhile.
            let (held, page) = (context.clone(), document.clone());
            let rest = Closure::<dyn FnMut()>::new(move || {
                let _ = if page.hidden() {
                    held.suspend()
                } else {
                    held.resume()
                };
            });
            let listener = rest.as_ref().unchecked_ref();
            document
                .add_event_listener_with_callback("visibilitychange", listener)
                .ok()?;
            rest.forget();
            Some(Self { context, voices })
        }
    }

    impl Speaker {
        /// What sounds from now on: nothing, for silence.
        pub(crate) fn play(&mut self, voices: &[Voice]) {
            if self.nodes.is_none() {
                if voices.is_empty() || self.is_missing {
                    return;
                }
                self.nodes = Nodes::new();
                self.is_missing = self.nodes.is_none();
            }
            let Some(nodes) = &self.nodes else {
                return;
            };
            // Held back until a click: asked again as each sound begins, it
            // starts once there has been one.
            let begins = !voices.is_empty() && !self.was_heard;
            self.was_heard = !voices.is_empty();
            if nodes.context.state() == AudioContextState::Suspended {
                if begins {
                    let _ = nodes.context.resume();
                }
                self.held = self.held.saturating_add(u8::from(self.was_heard));
            } else {
                self.held = 0;
            }
            self.slots.assign(voices);
            let now = nodes.context.current_time();
            for (slot, (oscillator, gain)) in self.slots.0.iter().zip(&nodes.voices) {
                if slot.wanted > 0.0 {
                    let _ = oscillator.frequency().set_value_at_time(slot.hertz, now);
                }
                let loud = slot.wanted * VOLUME;
                let _ = gain.gain().set_target_at_time(loud, now, f64::from(GLIDE));
            }
        }

        /// Whether something is to be heard and is not, for want of a click.
        pub(crate) fn is_held_back(&self) -> bool {
            self.held >= HELD
        }
    }
}

pub(crate) use out::Speaker;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod card {
    use std::sync::atomic::Ordering;

    use std::time::{Duration, Instant};

    use super::{
        Voice,
        out::{Speaker, Told, open},
    };

    #[test]
    fn what_the_window_said_long_ago_sounds_no_more() {
        let mut told = Told::default();
        let start = Instant::now();
        assert_eq!(told.sounding(start), []);
        let beep = Voice {
            hertz: Voice::BEEP,
            level: 1.0,
        };
        told.tell(&[beep], start);
        // A window draws every 16 ms: a quarter of a second is a slow one.
        assert_eq!(told.sounding(start + Duration::from_millis(250)), [beep]);
        // One that is hidden draws nothing, and its bench stands still.
        assert_eq!(told.sounding(start + Duration::from_millis(350)), []);
        told.tell(&[beep], start + Duration::from_secs(60));
        assert_eq!(told.sounding(start + Duration::from_secs(60)), [beep]);
        told.tell(&[], start + Duration::from_secs(61));
        assert_eq!(told.sounding(start + Duration::from_secs(61)), []);
    }

    /// Plays silence: it makes no noise, and proves the card is fed.
    #[test]
    #[ignore = "needs a sound card: without one it proves nothing"]
    fn the_sound_card_of_this_machine_asks_for_samples_and_gets_them() {
        let speaker = Speaker::default();
        let Some(_stream) = open(&speaker.told, &speaker.made) else {
            eprintln!("this machine has no sound card to try");
            return;
        };
        std::thread::sleep(std::time::Duration::from_millis(400));
        let made = speaker.made.load(Ordering::Relaxed);
        // A card takes 44 100 samples a second or more.
        assert!(made > 8_000, "{made} samples in 0.4 s");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: f32 = 48_000.0;

    fn voice(hertz: f32, level: f32) -> Voice {
        Voice { hertz, level }
    }

    /// How many times the samples go from below zero to above it.
    fn turns(samples: &[f32]) -> usize {
        let up = |pair: &&[f32]| pair[0] < 0.0 && pair[1] >= 0.0;
        samples.windows(2).filter(up).count()
    }

    fn loudest(samples: &[f32]) -> f32 {
        samples
            .iter()
            .fold(0.0, |most, sample| most.max(sample.abs()))
    }

    #[test]
    fn the_sound_is_found_by_its_words() {
        use crate::palette::tests::finds;
        finds(&[("mute", "sound")]);
    }

    #[test]
    fn a_voice_comes_out_as_its_note_and_no_louder_than_it_is() {
        let mut synth = Synth::new(RATE);
        let mut second = vec![0.0; 48_000];
        synth.fill(&mut second);
        assert_eq!(loudest(&second), 0.0);

        // The A that orchestras tune to, for a second.
        synth.set(&[voice(440.0, 1.0)]);
        synth.fill(&mut second);
        assert!((439..=441).contains(&turns(&second)), "{}", turns(&second));
        let most = loudest(&second);
        assert!(most > VOLUME * 0.95 && most < VOLUME * 1.25, "{most}");
        // Half as loud is half as high, and the beep of a buzzer is higher.
        synth.set(&[voice(2_300.0, 0.5)]);
        synth.fill(&mut second);
        synth.fill(&mut second);
        assert!(
            (2_299..=2_301).contains(&turns(&second)),
            "{}",
            turns(&second)
        );
        let most = loudest(&second);
        assert!(most > VOLUME * 0.47 && most < VOLUME * 0.63, "{most}");
    }

    #[test]
    fn a_voice_comes_and_goes_without_a_click() {
        let mut synth = Synth::new(RATE);
        synth.set(&[voice(440.0, 1.0)]);
        let mut samples = vec![0.0; 4_800];
        synth.fill(&mut samples);
        // It is not all there in the first tenth of a millisecond.
        assert!(loudest(&samples[..5]) < VOLUME * 0.1, "{:?}", &samples[..5]);
        assert!(loudest(&samples[2_400..]) > VOLUME * 0.95);
        // Told to stop, it fades: there still, and gone 40 ms later.
        synth.set(&[]);
        synth.fill(&mut samples);
        assert!(loudest(&samples[..48]) > VOLUME * 0.5);
        assert!(loudest(&samples[1_920..]) < VOLUME * 1e-3);
        synth.fill(&mut samples);
        assert_eq!(loudest(&samples), 0.0);
    }

    #[test]
    fn two_buzzers_are_heard_together() {
        let mut synth = Synth::new(RATE);
        synth.set(&[voice(440.0, 1.0), voice(660.0, 1.0)]);
        let mut second = vec![0.0; 48_000];
        synth.fill(&mut second);
        let most = loudest(&second);
        assert!(most > VOLUME * 1.9 && most < VOLUME * 2.5, "{most}");
        // And so many that it would be past what a speaker takes are cut.
        let many: Vec<Voice> = (1..=8_u8)
            .map(|n| voice(100.0 * f32::from(n), 1.0))
            .collect();
        synth.set(&many);
        synth.fill(&mut second);
        assert!(loudest(&second) <= 1.0);
        assert_eq!(
            synth
                .slots
                .0
                .iter()
                .filter(|slot| slot.wanted > 0.0)
                .count(),
            VOICES
        );
    }

    #[test]
    fn a_buzzer_that_goes_on_keeps_its_place_as_others_come_and_go() {
        let mut slots = Slots::default();
        let (low, beep, high) = (voice(440.0, 1.0), voice(2_300.0, 1.0), voice(523.0, 0.5));
        let wanted = |slots: &Slots| slots.0.map(|slot| (slot.hertz, slot.wanted));
        slots.assign(&[low]);
        assert_eq!(wanted(&slots)[..2], [(440.0, 1.0), (0.0, 0.0)]);
        slots.assign(&[beep, low]);
        assert_eq!(wanted(&slots)[..2], [(440.0, 1.0), (2_300.0, 1.0)]);
        // The first stops: the second stays where it is, and what comes next
        // takes the place that is free.
        slots.assign(&[beep]);
        assert_eq!(wanted(&slots)[..2], [(440.0, 0.0), (2_300.0, 1.0)]);
        slots.assign(&[high, beep]);
        assert_eq!(wanted(&slots)[..2], [(523.0, 0.5), (2_300.0, 1.0)]);
        // A note a hair off is the same buzzer, at its new note.
        slots.assign(&[voice(524.0, 0.5), beep]);
        assert_eq!(
            wanted(&slots)[..3],
            [(524.0, 0.5), (2_300.0, 1.0), (0.0, 0.0)]
        );
    }
}
