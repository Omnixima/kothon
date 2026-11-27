//! Kothon: on-device English punctuation for the English model's output.
//!
//! Parakeet English punctuates long dictations sparsely (a minute of speech
//! can come back with two full stops and no commas). This adds commas, full
//! stops and question marks with a small punctuation/true-case model
//! (1-800-BAD-CODE/punctuation_fullstop_truecase_english, Apache-2.0, ONNX,
//! ~210 MB), run on the CPU in tract in a few milliseconds per dictation.
//!
//! Only marks are taken from the model. Parakeet's words, casing and every
//! mark it already wrote are kept; a mark is added only after a word that has
//! none, and the word after a new sentence end is capitalised. So the
//! model's tokenizer can never put an `<unk>` (it has no `-`, for one) into
//! the text.
//!
//! Files (in `<models dir>/en-punct-pcs/`): `punct_cap_seg_en.onnx`,
//! `spe_32k_lc_en.model` (SentencePiece, read here into a `tokenizers`
//! Unigram model, which tokenizes identically).

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use anyhow::{anyhow, Context, Result};
use log::{info, warn};
use once_cell::sync::Lazy;
use tokenizers::models::unigram::Unigram;
use tokenizers::normalizers::unicode::NFKC;
use tokenizers::pre_tokenizers::metaspace::{Metaspace, PrependScheme};
use tokenizers::Tokenizer;
use tract_onnx::prelude::*;

pub const PUNCT_EN_DIR: &str = "en-punct-pcs";
const MODEL_FILE: &str = "punct_cap_seg_en.onnx";
const SPM_FILE: &str = "spe_32k_lc_en.model";

/// Tokens per model call, plus BOS and EOS: the model was trained on up to
/// 256.
const WINDOW_TOKENS: usize = 254;
const BOS: i64 = 1;
const EOS: i64 = 2;

/// The model's `post_preds` labels, in order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mark {
    None,
    Acronym,
    FullStop,
    Comma,
    Question,
}

const POST_LABELS: [Mark; 5] = [
    Mark::None,
    Mark::Acronym,
    Mark::FullStop,
    Mark::Comma,
    Mark::Question,
];

type Plan = std::sync::Arc<TypedSimplePlan>;

pub struct EnglishPunctuator {
    plan: Plan,
    tokenizer: Tokenizer,
}

impl EnglishPunctuator {
    pub fn load(dir: &Path) -> Result<Self> {
        let mut model = tract_onnx::onnx()
            .model_for_path(dir.join(MODEL_FILE))
            .map_err(|e| anyhow!("{e:#}"))?;
        let seq = model.symbols.sym("S");
        model
            .set_input_fact(0, i64::fact([1.to_dim(), seq.to_dim()]).into())
            .map_err(|e| anyhow!("{e:#}"))?;
        let plan = model
            .into_optimized()
            .and_then(|m| m.into_runnable())
            .map_err(|e| anyhow!("{e:#}"))?;
        let tokenizer = sentencepiece_tokenizer(&std::fs::read(dir.join(SPM_FILE))?)?;
        Ok(Self { plan, tokenizer })
    }

    /// One mark per word, read from each word's last sub-token; `None` for
    /// words with nothing for the model to read.
    fn predict(&self, words: &[String]) -> Result<Vec<Mark>> {
        let mut marks = vec![Mark::None; words.len()];
        let mut ids: Vec<i64> = Vec::new();
        let mut owners: Vec<usize> = Vec::new();
        for (w, word) in words.iter().enumerate() {
            if word.is_empty() {
                continue;
            }
            let enc = self
                .tokenizer
                .encode(word.as_str(), false)
                .map_err(|e| anyhow!(e))?;
            let word_ids = enc.get_ids();
            // A window never splits a word.
            if !ids.is_empty() && ids.len() + word_ids.len() > WINDOW_TOKENS {
                self.run_window(&ids, &owners, &mut marks)?;
                ids.clear();
                owners.clear();
            }
            for &id in word_ids.iter().take(WINDOW_TOKENS) {
                ids.push(id as i64);
                owners.push(w);
            }
        }
        if !ids.is_empty() {
            self.run_window(&ids, &owners, &mut marks)?;
        }
        Ok(marks)
    }

    fn run_window(&self, ids: &[i64], owners: &[usize], marks: &mut [Mark]) -> Result<()> {
        let mut input = Vec::with_capacity(ids.len() + 2);
        input.push(BOS);
        input.extend_from_slice(ids);
        input.push(EOS);
        let tensor = tract_ndarray::Array2::from_shape_vec((1, input.len()), input)?.into_tensor();
        let out = self
            .plan
            .run(tvec!(tensor.into()))
            .map_err(|e| anyhow!("{e:#}"))?;
        let post = out
            .get(1)
            .ok_or_else(|| anyhow!("model gave no post_preds"))?
            .to_plain_array_view::<i64>()
            .map_err(|e| anyhow!("{e:#}"))?;
        // A word's mark comes after its last sub-token.
        for (t, &w) in owners.iter().enumerate() {
            let label = post[[0, t + 1]];
            marks[w] = POST_LABELS
                .get(label as usize)
                .copied()
                .unwrap_or(Mark::None);
        }
        Ok(())
    }

    /// Punctuate English text, keeping its words, casing and marks.
    pub fn punctuate(&self, text: &str) -> Result<String> {
        let words: Vec<&str> = text.split_whitespace().collect();
        if words.is_empty() {
            return Ok(text.to_string());
        }
        let model_words: Vec<String> = words.iter().map(|w| model_word(w)).collect();
        let marks = self.predict(&model_words)?;
        Ok(merge(&words, &marks))
    }
}

/// What the model reads for a word: lowercase, without the marks it
/// predicts or quotes around it.
fn model_word(word: &str) -> String {
    word.trim_matches(|c: char| is_mark(c) || matches!(c, '"' | '“' | '”' | '(' | ')'))
        .to_lowercase()
}

fn is_mark(c: char) -> bool {
    matches!(c, '.' | ',' | '?' | '!' | ';' | ':' | '…')
}

/// Join `words` with the model's `marks` added where a word has no mark of
/// its own, capitalising the word after a sentence end the model added.
fn merge(words: &[&str], marks: &[Mark]) -> String {
    let mut out = String::new();
    let mut capitalise_next = false;
    for (i, word) in words.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        let mut word = word.to_string();
        if capitalise_next {
            word = capitalise(&word);
        }
        capitalise_next = false;
        let has_mark = word.trim_end_matches(['"', '”', ')']).ends_with(is_mark);
        let mark = marks.get(i).copied().unwrap_or(Mark::None);
        // Only after a letter or digit: a mark after "-" or "&" is noise.
        let ends_in_letter = word.chars().last().is_some_and(char::is_alphanumeric);
        if !has_mark && ends_in_letter {
            match mark {
                Mark::FullStop => word.push('.'),
                Mark::Comma => word.push(','),
                Mark::Question => word.push('?'),
                Mark::None | Mark::Acronym => {}
            }
            capitalise_next = matches!(mark, Mark::FullStop | Mark::Question);
        }
        out.push_str(&word);
    }
    out
}

/// Capitalise a lowercase word; a word with a capital already (iPhone,
/// eBay) is written as the speaker's model spelled it.
fn capitalise(word: &str) -> String {
    if word.chars().any(char::is_uppercase) {
        return word.to_string();
    }
    let mut chars = word.chars();
    match chars.next() {
        Some(first) if first.is_lowercase() => first.to_uppercase().chain(chars).collect(),
        _ => word.to_string(),
    }
}

/// A `tokenizers` Unigram tokenizer from a SentencePiece `.model` file
/// (protobuf `ModelProto`: field 1 holds the pieces, each with its text in
/// field 1 and its score in field 2), with SentencePiece's normalisation
/// and word boundaries.
fn sentencepiece_tokenizer(bytes: &[u8]) -> Result<Tokenizer> {
    let mut vocab: Vec<(String, f64)> = Vec::new();
    let mut r = Reader { buf: bytes, pos: 0 };
    while let Some((field, wire)) = r.key()? {
        if field == 1 && wire == 2 {
            let piece = r.bytes()?;
            let mut p = Reader { buf: piece, pos: 0 };
            let (mut text, mut score) = (String::new(), 0.0f64);
            while let Some((f, w)) = p.key()? {
                match (f, w) {
                    (1, 2) => text = String::from_utf8(p.bytes()?.to_vec())?,
                    (2, 5) => score = f32::from_le_bytes(p.fixed32()?) as f64,
                    _ => p.skip(w)?,
                }
            }
            vocab.push((text, score));
        } else {
            r.skip(wire)?;
        }
    }
    if vocab.len() < 4 {
        return Err(anyhow!("SentencePiece model has no pieces"));
    }
    let unigram = Unigram::from(vocab, Some(0), false).map_err(|e| anyhow!(e))?;
    let mut tokenizer = Tokenizer::new(unigram);
    tokenizer.with_normalizer(Some(NFKC));
    tokenizer.with_pre_tokenizer(Some(Metaspace::new('▁', PrependScheme::Always, true)));
    Ok(tokenizer)
}

/// Just enough protobuf to read a SentencePiece model.
struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn varint(&mut self) -> Result<u64> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let b = *self.buf.get(self.pos).ok_or_else(|| anyhow!("truncated"))?;
            self.pos += 1;
            v |= u64::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                return Ok(v);
            }
        }
        Err(anyhow!("bad varint"))
    }

    fn key(&mut self) -> Result<Option<(u64, u64)>> {
        if self.pos >= self.buf.len() {
            return Ok(None);
        }
        let k = self.varint()?;
        Ok(Some((k >> 3, k & 7)))
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let end = self.pos.checked_add(n).filter(|&e| e <= self.buf.len());
        let end = end.ok_or_else(|| anyhow!("truncated"))?;
        let s = &self.buf[self.pos..end];
        self.pos = end;
        Ok(s)
    }

    fn bytes(&mut self) -> Result<&'a [u8]> {
        let n = self.varint()? as usize;
        self.take(n)
    }

    fn fixed32(&mut self) -> Result<[u8; 4]> {
        Ok(self.take(4)?.try_into()?)
    }

    fn skip(&mut self, wire: u64) -> Result<()> {
        match wire {
            0 => self.varint().map(|_| ()),
            1 => self.take(8).map(|_| ()),
            2 => self.bytes().map(|_| ()),
            5 => self.take(4).map(|_| ()),
            _ => Err(anyhow!("unsupported wire type {wire}")),
        }
    }
}

/// Loaded on first use (or by `preload`); dropped by `unload`.
static PUNCTUATOR: Lazy<Mutex<Option<(PathBuf, EnglishPunctuator)>>> =
    Lazy::new(|| Mutex::new(None));

pub fn is_installed(models_dir: &Path) -> bool {
    let dir = models_dir.join(PUNCT_EN_DIR);
    dir.join(MODEL_FILE).exists() && dir.join(SPM_FILE).exists()
}

fn with_punctuator<T>(models_dir: &Path, f: impl FnOnce(&EnglishPunctuator) -> T) -> Result<T> {
    let dir = models_dir.join(PUNCT_EN_DIR);
    let mut slot = PUNCTUATOR
        .lock()
        .map_err(|_| anyhow!("English punctuator lock poisoned"))?;
    if slot.as_ref().map(|(d, _)| d != &dir).unwrap_or(true) {
        let t = std::time::Instant::now();
        let p =
            EnglishPunctuator::load(&dir).with_context(|| format!("loading {}", dir.display()))?;
        info!(
            "Kothon: loaded English punctuator in {} ms",
            t.elapsed().as_millis()
        );
        *slot = Some((dir, p));
    }
    Ok(f(&slot.as_ref().expect("just loaded").1))
}

/// Load the model ahead of the first English dictation.
pub fn preload(models_dir: &Path) {
    if is_installed(models_dir) {
        if let Err(e) = with_punctuator(models_dir, |_| ()) {
            warn!("Kothon: English punctuator failed to load: {e:#}");
        }
    }
}

/// Free the model (with the English model it serves).
pub fn unload() {
    if let Ok(mut slot) = PUNCTUATOR.lock() {
        if slot.take().is_some() {
            info!("Kothon: unloaded English punctuator");
        }
    }
}

/// Punctuate `text`, or return it unchanged if the model is missing or fails.
pub fn punctuate_or_passthrough(text: &str) -> String {
    let Some(models_dir) = crate::kothon_punct::models_dir() else {
        return text.to_string();
    };
    if text.trim().is_empty() || !is_installed(&models_dir) {
        return text.to_string();
    }
    let t = std::time::Instant::now();
    match with_punctuator(&models_dir, |p| p.punctuate(text)) {
        Ok(Ok(out)) => {
            info!(
                "Kothon: English punctuation, {} words in {:.1} ms",
                text.split_whitespace().count(),
                t.elapsed().as_secs_f64() * 1000.0
            );
            out
        }
        Ok(Err(e)) | Err(e) => {
            warn!("Kothon: English punctuation failed, keeping the text: {e:#}");
            text.to_string()
        }
    }
}

/// Load the punctuator in the background when an English model loads,
/// downloading it first (~210 MB, once) if it isn't on disk.
pub fn preload_in_background() {
    let Some(dir) = crate::kothon_punct::models_dir() else {
        return;
    };
    if is_installed(&dir) {
        std::thread::spawn(move || preload(&dir));
    } else {
        tauri::async_runtime::spawn(async move {
            match download(&dir).await {
                Ok(()) => {
                    let _ = tauri::async_runtime::spawn_blocking(move || preload(&dir)).await;
                }
                Err(e) => warn!("Kothon: couldn't download the English punctuation model: {e:#}"),
            }
        });
    }
}

/// Where the model downloads from, pinned to one revision.
// TODO(release): switch to an omnixima mirror of these two files.
const PUNCT_EN_REPO_URL: &str = "https://huggingface.co/1-800-BAD-CODE/punctuation_fullstop_truecase_english/resolve/b26fd1c40e88678859048898218ea4edcc24c84a";
/// Each file's SHA-256, checked after download.
const PUNCT_EN_FILES: [(&str, &str); 2] = [
    (
        SPM_FILE,
        "9e86d0263de80b3b68327a21f5350c8cdf846e4c4400253c9baf05e3d44871c3",
    ),
    (
        MODEL_FILE,
        "dd922d459da618cd324280889740608b76fb3e9e61d3f402291be1251f91421b",
    ),
];

static DOWNLOADING: Lazy<tokio::sync::Mutex<()>> = Lazy::new(|| tokio::sync::Mutex::new(()));

/// Fetch the model's files into `<models dir>/en-punct-pcs`.
async fn download(models_dir: &Path) -> Result<()> {
    use sha2::{Digest, Sha256};
    let _one_at_a_time = DOWNLOADING.lock().await;
    if is_installed(models_dir) {
        return Ok(());
    }
    let dir = models_dir.join(PUNCT_EN_DIR);
    std::fs::create_dir_all(&dir)?;
    let client = reqwest::Client::new();
    // The ONNX file last: its presence marks the model as installed.
    for (name, sha256) in PUNCT_EN_FILES {
        if dir.join(name).exists() {
            continue;
        }
        let url = format!("{PUNCT_EN_REPO_URL}/{name}");
        let bytes = client
            .get(&url)
            .send()
            .await?
            .error_for_status()?
            .bytes()
            .await?;
        let digest = format!("{:x}", Sha256::digest(&bytes));
        if digest != sha256 {
            return Err(anyhow!("checksum mismatch for {name}"));
        }
        let partial = dir.join(format!("{name}.partial"));
        std::fs::write(&partial, &bytes)?;
        std::fs::rename(&partial, dir.join(name))?;
    }
    info!("Kothon: downloaded the English punctuation model");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use Mark::{Acronym as A, Comma as C, FullStop as F, None as N, Question as Q};

    fn words(text: &str) -> Vec<&str> {
        text.split_whitespace().collect()
    }

    #[test]
    fn adds_marks_where_words_have_none() {
        let w = words("well maybe for this one we were focusing");
        let m = [C, N, N, N, C, N, N, F];
        assert_eq!(merge(&w, &m), "well, maybe for this one, we were focusing.");
    }

    #[test]
    fn keeps_every_mark_parakeet_wrote() {
        let w = words("What are your thoughts right now?");
        assert_eq!(
            merge(&w, &[N, N, N, N, N, F]),
            "What are your thoughts right now?"
        );
        let w = words("Hello, world.");
        assert_eq!(merge(&w, &[F, C]), "Hello, world.");
    }

    #[test]
    fn hyphenated_words_pass_through_untouched() {
        let w = words("provide up-to-date things");
        assert_eq!(merge(&w, &[N, C, F]), "provide up-to-date, things.");
        assert!(!merge(&w, &[N, N, N]).contains("unk"));
    }

    #[test]
    fn acronyms_are_left_as_written() {
        let w = words("replaced by Ed Davey MP Norman Lamb");
        assert_eq!(
            merge(&w, &[N, N, N, N, A, N, N]),
            "replaced by Ed Davey MP Norman Lamb"
        );
    }

    #[test]
    fn capitalises_only_after_a_new_sentence_end() {
        let w = words("it is dying our business is fine");
        assert_eq!(
            merge(&w, &[N, N, F, N, N, N, Q]),
            "it is dying. Our business is fine?"
        );
        // Words already capitalised, and Parakeet's own sentence ends, are
        // left alone.
        let w = words("Stop. then iPhone and eBay");
        assert_eq!(merge(&w, &[N, F, N, F, N]), "Stop. then. iPhone and. eBay");
    }

    #[test]
    fn no_mark_after_symbols() {
        let w = words("version 2 - done");
        assert_eq!(merge(&w, &[N, F, C, F]), "version 2. - done.");
        let w = words("costs $5");
        assert_eq!(merge(&w, &[N, F]), "costs $5.");
    }

    #[test]
    fn model_reads_bare_lowercase_words() {
        assert_eq!(model_word("Right?"), "right");
        assert_eq!(model_word("\"Hello,\""), "hello");
        assert_eq!(model_word("up-to-date"), "up-to-date");
        assert_eq!(model_word("."), "");
    }

    #[test]
    fn reads_sentencepiece_pieces() {
        // ModelProto { pieces: [{piece: "<unk>", score: 0}, {"<s>"}, {"</s>"},
        // {"▁hi", -1.5}] } plus an unknown field to skip.
        fn piece(text: &str, score: f32) -> Vec<u8> {
            let mut p = vec![0x0a, text.len() as u8];
            p.extend_from_slice(text.as_bytes());
            p.push(0x15);
            p.extend_from_slice(&score.to_le_bytes());
            p
        }
        let mut model = Vec::new();
        for (t, s) in [("<unk>", 0.0), ("<s>", 0.0), ("</s>", 0.0), ("▁hi", -1.5)] {
            let p = piece(t, s);
            model.push(0x0a);
            model.push(p.len() as u8);
            model.extend(p);
        }
        model.extend([0x10, 0x05]); // field 2, varint 5
        let tok = sentencepiece_tokenizer(&model).unwrap();
        assert_eq!(tok.encode("hi", false).unwrap().get_ids(), &[3]);
    }
}
