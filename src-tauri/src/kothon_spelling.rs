//! Kothon: standard Bengali spelling (প্রমিত বানান) for Bengali model output.
//!
//! Three rule-based passes, a few µs per dictation:
//! 1. Unicode cleanup: composed vowel signs (ো ৌ), precomposed য় ড় ঢ়, khanda ta,
//!    ya-phala without a nukta, and stray zero-width characters.
//! 2. Old spellings to Bangla Academy standard ones (তৈরী → তৈরি, সরকারী → সরকারি),
//!    whole words or a known stem plus a common suffix.
//! 3. A sentence-final কি after a non-verb is the pronoun "what" (কী):
//!    "রাজধানী কি?" → "রাজধানী কী?", while "যাবে কি?" (yes/no) stays.
//!
//! Measured on Google SVQ questions: WER 13.9 → 12.7 (Bangladesh) and 16.6 → 15.1
//! (West Bengal) with the Conformer; no change on FLEURS or Common Voice.

use std::collections::HashMap;

use once_cell::sync::Lazy;
use regex::Regex;

/// Old or non-standard stem → standard stem. Only common, unambiguous words.
const STANDARD: &[(&str, &str)] = &[
    ("তৈরী", "তৈরি"),
    ("সরকারী", "সরকারি"),
    ("বেসরকারী", "বেসরকারি"),
    ("দরকারী", "দরকারি"),
    ("জরুরী", "জরুরি"),
    ("দাবী", "দাবি"),
    ("গাড়ী", "গাড়ি"),
    ("বাড়ী", "বাড়ি"),
    ("শাড়ী", "শাড়ি"),
    ("পাখী", "পাখি"),
    ("হাতী", "হাতি"),
    ("ইংরেজী", "ইংরেজি"),
    ("বাঙালী", "বাঙালি"),
    ("বাঙ্গালী", "বাঙালি"),
    ("জার্মানী", "জার্মানি"),
    ("ফরাসী", "ফরাসি"),
    ("জাপানী", "জাপানি"),
    ("আরবী", "আরবি"),
    ("ফারসী", "ফারসি"),
    ("হিন্দী", "হিন্দি"),
    ("পাকিস্তানী", "পাকিস্তানি"),
    ("বাংলাদেশী", "বাংলাদেশি"),
    ("শ্রেণী", "শ্রেণি"),
    ("কাহিনী", "কাহিনি"),
    ("রাণী", "রানি"),
    ("রানী", "রানি"),
    ("বেগুনী", "বেগুনি"),
    ("মৌসুমী", "মৌসুমি"),
    ("চাকরী", "চাকরি"),
    ("দেরী", "দেরি"),
    ("তরকারী", "তরকারি"),
    ("শিকারী", "শিকারি"),
    ("পাহাড়ী", "পাহাড়ি"),
    ("ধরণ", "ধরন"),
    ("উচিৎ", "উচিত"),
    ("রেফারী", "রেফারি"),
    ("ফ্রী", "ফ্রি"),
    ("কোম্পানী", "কোম্পানি"),
    ("ডিগ্রী", "ডিগ্রি"),
    ("সিঁড়ী", "সিঁড়ি"),
    ("নীচে", "নিচে"),
    ("নীচ", "নিচ"),
    ("কিভাবে", "কীভাবে"),
    ("কিসের", "কীসের"),
    ("কিসে", "কীসে"),
    ("গ্রীস", "গ্রিস"),
    ("খ্রীষ্টান", "খ্রিস্টান"),
    ("খ্রীস্টান", "খ্রিস্টান"),
    ("খ্রিষ্টান", "খ্রিস্টান"),
    ("খ্রীষ্টাব্দ", "খ্রিস্টাব্দ"),
    ("খ্রিষ্টাব্দ", "খ্রিস্টাব্দ"),
    ("খ্রীষ্টপূর্ব", "খ্রিস্টপূর্ব"),
    ("খ্রিষ্টপূর্ব", "খ্রিস্টপূর্ব"),
    ("স্টেশান", "স্টেশন"),
    ("জানুয়ারী", "জানুয়ারি"),
    ("ফেব্রুয়ারী", "ফেব্রুয়ারি"),
    ("সঙ্গীত", "সংগীত"),
    ("সনাক্ত", "শনাক্ত"),
    ("পরগণা", "পরগনা"),
    ("ব্যতিত", "ব্যতীত"),
    ("প্রাণহানী", "প্রাণহানি"),
    ("জনগন", "জনগণ"),
    ("কারন", "কারণ"),
    ("দৃড়", "দৃঢ়"),
    ("ধুমকেতু", "ধূমকেতু"),
    ("বিদেশী", "বিদেশি"),
    ("দেশী", "দেশি"),
    ("স্বদেশী", "স্বদেশি"),
    ("সাথী", "সাথি"),
    ("আমদানী", "আমদানি"),
    ("রপ্তানী", "রপ্তানি"),
    ("পশমী", "পশমি"),
    ("বাড়ীর", "বাড়ির"),
];

/// Endings a stem may carry and still be rewritten (র, ের, কে, টি, গুলো ...).
const SUFFIXES: &[&str] = &[
    "",
    "র",
    "ের",
    "কে",
    "তে",
    "য়",
    "ে",
    "রা",
    "দের",
    "টি",
    "টা",
    "গুলো",
    "গুলি",
    "গুলোর",
    "টির",
    "টার",
    "ও",
    "ই",
    "ভাবে",
    "রাও",
    "রই",
    "দেরও",
    "টিও",
];

/// Endings of finite verbs: "<verb> কি" is the yes/no particle, not "what".
const VERB_ENDINGS: &[&str] = &[
    "বে",
    "বেন",
    "বি",
    "ব",
    "ছে",
    "ছেন",
    "ছিস",
    "ছিল",
    "ছিলেন",
    "লো",
    "ল",
    "লেন",
    "লাম",
    "লে",
    "তো",
    "তেন",
    "চ্ছে",
    "চ্ছেন",
    "েন",
    "ছ",
    "লি",
    "বো",
    "আছে",
    "নেই",
    "হয়",
    "পারে",
    "পারবে",
    "যায়",
    "গেছে",
    "হবে",
    "না",
];

static MAP: Lazy<HashMap<String, String>> = Lazy::new(|| {
    let mut m = HashMap::new();
    for (old, new) in STANDARD {
        let (old, new) = (clean_unicode(old), clean_unicode(new));
        for s in SUFFIXES {
            m.entry(format!("{old}{s}"))
                .or_insert_with(|| format!("{new}{s}"));
        }
    }
    m
});

static WORD: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"[\u{0980}-\u{09FF}\u{200C}\u{200D}]+").unwrap());
static FINAL_KI: Lazy<Regex> = Lazy::new(|| Regex::new(r"(\S+)(\s+)কি(\s*(?:[?।!.]|$))").unwrap());

/// Canonical Bengali code points: what NFC does for Bengali, plus the
/// precomposed nukta letters NFC leaves decomposed.
pub fn clean_unicode(text: &str) -> String {
    let s = text
        .replace("\u{09C7}\u{09BE}", "\u{09CB}") // ে + া → ো
        .replace("\u{09C7}\u{09D7}", "\u{09CC}") // ে + ৗ → ৌ
        .replace("\u{09AF}\u{09BC}", "\u{09DF}") // য় → য়
        .replace("\u{09A1}\u{09BC}", "\u{09DC}") // ড় → ড়
        .replace("\u{09A2}\u{09BC}", "\u{09DD}") // ঢ় → ঢ়
        .replace("\u{09A4}\u{09CD}\u{200D}", "\u{09CE}") // ত্‍ → ৎ
        .replace("\u{09CD}\u{09DF}", "\u{09CD}\u{09AF}"); // ্য় → ্য
                                                          // Drop zero-width characters, except ZWJ after র (র‍্য) and ZWNJ before
                                                          // a hasanta, which change how the text renders.
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    for (i, &c) in chars.iter().enumerate() {
        let keep = match c {
            '\u{200D}' => i > 0 && chars[i - 1] == 'র',
            '\u{200C}' => chars.get(i + 1) == Some(&'\u{09CD}'),
            '\u{200B}' | '\u{2060}' | '\u{FEFF}' => false,
            _ => true,
        };
        if keep {
            out.push(c);
        }
    }
    out
}

/// Passes 1 and 2: canonical code points and standard spellings.
pub fn standardize(text: &str) -> String {
    let s = clean_unicode(text);
    WORD.replace_all(&s, |c: &regex::Captures| {
        MAP.get(&c[0]).cloned().unwrap_or_else(|| c[0].to_string())
    })
    .into_owned()
}

/// Pass 3: sentence-final কি after a non-verb becomes কী. Run after
/// punctuation, so every sentence end (। ?) counts, not only the last.
pub fn fix_final_ki(text: &str) -> String {
    FINAL_KI
        .replace_all(text, |c: &regex::Captures| {
            let prev = c[1].trim_end_matches(['?', '।', '!', ',', '.']);
            if VERB_ENDINGS.iter().any(|e| prev.ends_with(e)) {
                c[0].to_string()
            } else {
                format!("{}{}কী{}", &c[1], &c[2], &c[3])
            }
        })
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_spellings() {
        assert_eq!(standardize("এটা তৈরী করা সরকারী কাজ"), "এটা তৈরি করা সরকারি কাজ");
        assert_eq!(standardize("গাড়ীতে বাড়ীর"), clean_unicode("গাড়িতে বাড়ির"));
        assert_eq!(standardize("জাতীয় দল"), clean_unicode("জাতীয় দল"));
    }

    #[test]
    fn unicode() {
        assert_eq!(clean_unicode("ব\u{09CD}\u{09DF}াখ্যা"), "ব\u{09CD}\u{09AF}াখ্যা");
        assert_eq!(clean_unicode("\u{0995}\u{09C7}\u{09BE}"), "কো");
        assert_eq!(clean_unicode("হ\u{09AF}\u{09BC}"), "হ\u{09DF}");
        assert_eq!(clean_unicode("র\u{200D}্যাব"), "র\u{200D}্যাব");
        assert_eq!(clean_unicode("ক\u{200B}খ"), "কখ");
    }

    #[test]
    fn final_ki() {
        assert_eq!(fix_final_ki("বাংলাদেশের রাজধানী কি?"), "বাংলাদেশের রাজধানী কী?");
        assert_eq!(fix_final_ki("তোমার নাম কি"), "তোমার নাম কী");
        assert_eq!(fix_final_ki("তুমি যাবে কি?"), "তুমি যাবে কি?");
        assert_eq!(fix_final_ki("তুমি কি যাবে?"), "তুমি কি যাবে?");
        assert_eq!(
            fix_final_ki("এর মানে কি? সে আসবে কি?"),
            "এর মানে কী? সে আসবে কি?"
        );
    }
}
