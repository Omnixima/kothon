//! Kothon: whether a main-shortcut dictation was spoken in English (Auto
//! English). Two pieces of evidence, tried in order:
//!
//! 1. The language detector: a sure "English" switches outright.
//! 2. For takes with enough speech: the Bengali model's own confidence. A
//!    Bengali model that is unsure of its words (English speech comes out
//!    as low-confidence transliteration) earns one English decode, and the
//!    take switches only if the English model is confident.
//!
//! A confident Bengali decode never runs the English model, so Bangla
//! dictations pay nothing for step 2.

/// How sure the detector must be that a dictation is English.
pub const KOTHON_ENGLISH_MIN_P: f32 = 0.8;

/// Seconds of speech a take needs before the confidence check applies. Very
/// short Bangla can decode with low confidence; `0.0` applies it to all
/// lengths.
pub const KOTHON_CONF_MIN_SPEECH: f32 = 2.0;

/// Below this Bengali confidence, the English model gets a try.
pub const KOTHON_BN_CONF_MAX: f32 = 0.9;

/// The English model's confidence needed to switch on that try.
pub const KOTHON_EN_CONF_MIN: f32 = 0.93;

/// The confidence check runs only when the detector leaves English possible.
/// Bengali with English loanwords ("সাইন আপ", "ডোনেশন") can leave the
/// Bengali model unsure, and the English model then writes a confident wrong
/// sentence; the detector is certain those are Bengali (p(en) 0.000).
pub const KOTHON_CONF_MIN_P_EN: f32 = 0.01;

/// What the language detector found in a take's speech.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LanguageCheck {
    /// The detector's p(English); `None` when it couldn't run.
    pub p_en: Option<f32>,
    /// Seconds of speech the check heard (at most its window).
    pub speech_secs: f32,
}

impl LanguageCheck {
    /// No speech heard, no detector result.
    pub const NONE: Self = Self {
        p_en: None,
        speech_secs: 0.0,
    };
}

/// What to do after the Bengali decode and the language check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The detector is sure: decode in English and use it.
    English,
    /// Decode in English; use it if [`accept_english`] says so.
    TryEnglish,
    /// Keep the Bengali text; the English model doesn't run.
    Bangla,
}

impl Step {
    pub fn decodes_english(self) -> bool {
        self != Self::Bangla
    }
}

/// The step for a take, given the check and the Bengali decode's mean
/// token confidence (`None` when the model reported none).
pub fn first_step(check: LanguageCheck, bn_conf: Option<f32>) -> Step {
    first_step_with(check, bn_conf, KOTHON_CONF_MIN_SPEECH)
}

fn first_step_with(check: LanguageCheck, bn_conf: Option<f32>, min_speech: f32) -> Step {
    if check.p_en.is_some_and(|p| p >= KOTHON_ENGLISH_MIN_P) {
        return Step::English;
    }
    let enough_speech = check.speech_secs > 0.0 && check.speech_secs >= min_speech;
    let english_possible = check.p_en.is_some_and(|p| p >= KOTHON_CONF_MIN_P_EN);
    match bn_conf {
        Some(conf) if enough_speech && english_possible && conf < KOTHON_BN_CONF_MAX => {
            Step::TryEnglish
        }
        _ => Step::Bangla,
    }
}

/// Whether a [`Step::TryEnglish`] decode is confident enough to use.
pub fn accept_english(en_conf: Option<f32>) -> bool {
    en_conf.is_some_and(|c| c >= KOTHON_EN_CONF_MIN)
}

/// Token-weighted mean confidence over a decode's transcripts (its chunks).
/// `None` when the model reported none; `Some(0.0)` when it heard nothing at
/// all, which is as unsure as a decode can be.
pub fn mean_token_confidence(transcripts: &[transcribe_cpp::Transcript]) -> Option<f32> {
    let (sum, n) = transcripts
        .iter()
        .flat_map(|t| t.tokens.iter())
        .map(|t| t.p)
        .filter(|p| p.is_finite())
        .fold((0.0f64, 0usize), |(s, n), p| (s + p as f64, n + 1));
    if n > 0 {
        Some((sum / n as f64) as f32)
    } else if transcripts.iter().all(|t| t.text.trim().is_empty()) {
        Some(0.0)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use transcribe_cpp::{Token, Transcript};

    fn check(p_en: Option<f32>, speech_secs: f32) -> LanguageCheck {
        LanguageCheck { p_en, speech_secs }
    }

    #[test]
    fn sure_detector_switches_whatever_the_confidence() {
        assert_eq!(first_step(check(Some(0.8), 0.5), Some(0.99)), Step::English);
        assert_eq!(first_step(check(Some(0.97), 9.0), None), Step::English);
    }

    #[test]
    fn unsure_bengali_with_enough_speech_tries_english() {
        assert_eq!(
            first_step(check(Some(0.01), 2.0), Some(0.89)),
            Step::TryEnglish
        );
        assert_eq!(
            first_step(check(Some(0.21), 5.0), Some(0.2)),
            Step::TryEnglish
        );
    }

    #[test]
    fn confident_bengali_never_decodes_english() {
        assert_eq!(first_step(check(Some(0.79), 5.0), Some(0.9)), Step::Bangla);
        assert_eq!(first_step(check(Some(0.0), 5.0), Some(0.99)), Step::Bangla);
        assert!(!Step::Bangla.decodes_english());
    }

    #[test]
    fn short_takes_rely_on_the_detector_alone() {
        assert_eq!(first_step(check(Some(0.0), 1.99), Some(0.2)), Step::Bangla);
        assert_eq!(
            first_step(check(Some(0.85), 1.0), Some(0.99)),
            Step::English
        );
    }

    #[test]
    fn zero_min_speech_applies_to_all_lengths_but_not_silence() {
        let c = |s| check(Some(0.1), s);
        assert_eq!(first_step_with(c(0.4), Some(0.5), 0.0), Step::TryEnglish);
        assert_eq!(first_step_with(c(0.0), Some(0.5), 0.0), Step::Bangla);
    }

    #[test]
    fn bengali_the_detector_is_sure_of_stays_bengali() {
        // Mamun's take 578, "দিয়ে আগে সাইন আপ করতে হবে": pasted as "D sign up."
        assert_eq!(first_step(check(Some(0.0), 2.8), Some(0.86)), Step::Bangla);
        // Take 581, "এক হাজার টাকা ডোনেশন দিয়া": pasted as "I'm not sure if
        // I can do."
        assert_eq!(first_step(check(Some(0.0), 2.7), Some(0.75)), Step::Bangla);
        // No detector result: no confidence check either.
        assert_eq!(first_step(check(None, 5.0), Some(0.2)), Step::Bangla);
    }

    #[test]
    fn no_bengali_confidence_keeps_bangla() {
        assert_eq!(first_step(check(Some(0.5), 5.0), None), Step::Bangla);
    }

    #[test]
    fn english_needs_a_confident_decode() {
        assert!(accept_english(Some(0.93)));
        assert!(!accept_english(Some(0.929)));
        assert!(!accept_english(None));
    }

    fn transcript(text: &str, ps: &[f32]) -> Transcript {
        Transcript {
            text: text.to_string(),
            tokens: ps
                .iter()
                .map(|&p| Token {
                    p,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn confidence_is_token_weighted_over_chunks() {
        let chunks = [transcript("a", &[1.0, 1.0, 1.0]), transcript("b", &[0.0])];
        assert_eq!(mean_token_confidence(&chunks), Some(0.75));
    }

    #[test]
    fn confidence_skips_tokens_without_one() {
        let chunks = [transcript("a", &[f32::NAN, 0.5])];
        assert_eq!(mean_token_confidence(&chunks), Some(0.5));
    }

    #[test]
    fn empty_decode_is_unsure_and_missing_tokens_unknown() {
        assert_eq!(mean_token_confidence(&[transcript(" ", &[])]), Some(0.0));
        assert_eq!(mean_token_confidence(&[]), Some(0.0));
        assert_eq!(mean_token_confidence(&[transcript("আমি", &[])]), None);
    }
}
