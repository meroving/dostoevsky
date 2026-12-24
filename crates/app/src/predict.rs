//! Inkpad's offline next-word and word-completion model, ported from `internal/predict`:
//! trigram and bigram counts with back-off, which also learns from what the writer types.
//! Pure: `inkpad.rs` builds it from the embedded tables; the page asks it for a suggestion.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::RwLock;

use serde::{Deserialize, Serialize};

pub type Counts = HashMap<String, f64>;

const START: &str = "<s>";

/// Letters, apostrophes and the curly apostrophe: the characters of a word.
pub fn is_word(c: char) -> bool {
    c.is_alphabetic() || c == '\'' || c == '’'
}

/// The words of the sentence before the end of `before` (lower-cased), as the model reads them.
pub fn context(before: &str) -> Vec<String> {
    let start = before.rfind(['.', '!', '?', ';', ':']).map_or(0, |i| i + 1);
    before[start..].to_lowercase().split(|c: char| !is_word(c)).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

/// The model's static tables (fixed once built) and what the writer has typed (guarded).
pub struct Model {
    uni: HashMap<String, f64>,
    display: HashMap<String, String>,
    big: HashMap<String, Counts>,
    seed_b: HashMap<String, Counts>,
    seed_t: HashMap<String, Counts>,
    /// Common words by frequency, for completing a partial word nothing else suggests.
    vocab: Vec<String>,
    user: RwLock<User>,
}

/// What the writer has typed, in the same shape `learned` files are written in.
#[derive(Default, Serialize, Deserialize)]
struct User {
    #[serde(default)]
    bigrams: HashMap<String, Counts>,
    #[serde(default)]
    trigrams: HashMap<String, Counts>,
}

impl Model {
    /// Builds a model from `word<TAB>frequency` lines, `first<TAB>next:count …` bigram lines and
    /// seed sentences.
    pub fn new(words: &str, bigrams: &str, corpus: &str) -> Model {
        let mut m = Model {
            uni: HashMap::new(),
            display: HashMap::new(),
            big: HashMap::new(),
            seed_b: HashMap::new(),
            seed_t: HashMap::new(),
            vocab: Vec::new(),
            user: RwLock::new(User::default()),
        };
        for line in words.lines() {
            let Some((w, n)) = line.split_once('\t') else { continue };
            let f: f64 = n.parse().unwrap_or(0.0);
            let l = w.to_lowercase();
            if l != w {
                m.display.insert(l.clone(), w.to_string());
            }
            if f > 20000.0 && !l.ends_with("'s") {
                m.vocab.push(l.clone());
            }
            m.uni.insert(l, f);
        }
        m.display.insert("i".into(), "I".into());
        let uni = &m.uni;
        m.vocab.sort_by(|a, b| uni[b.as_str()].partial_cmp(&uni[a.as_str()]).unwrap_or(Ordering::Equal).then_with(|| a.cmp(b)));
        for line in bigrams.lines() {
            let Some((head, rest)) = line.split_once('\t') else { continue };
            let mut c = Counts::new();
            for p in rest.split_whitespace() {
                let (w, n) = p.split_once(':').unwrap_or((p, ""));
                c.insert(w.to_string(), n.parse().unwrap_or(0.0));
            }
            m.big.insert(head.to_string(), c);
        }
        for s in sentences(corpus) {
            train(&mut m.seed_b, &mut m.seed_t, &s);
        }
        m
    }

    /// Records one word the writer finished, after the words before it in the sentence.
    pub fn learn(&self, before: &[String], word: &str) {
        let w = word.to_lowercase();
        let mut u = self.user.write().unwrap_or_else(|e| e.into_inner());
        let mut p1: &str = START;
        if let Some(last) = before.last() {
            p1 = last;
            let p2 = if before.len() > 1 { before[before.len() - 2].as_str() } else { START };
            bump(&mut u.trigrams, &format!("{p2} {p1}"), &w);
        }
        bump(&mut u.bigrams, p1, &w);
    }

    /// How strongly `next` follows `prev` (0 = never seen, up to 1).
    pub fn context_score(&self, prev: &str, next: &str) -> f64 {
        let u = self.user.read().unwrap_or_else(|e| e.into_inner());
        let mut s: f64 = 0.0;
        for src in [&self.big, &self.seed_b, &u.bigrams] {
            let Some(c) = src.get(prev) else { continue };
            let v = c.get(next).copied().unwrap_or(0.0);
            if v == 0.0 {
                continue;
            }
            let top = c.values().fold(0.0_f64, |a, &b| a.max(b));
            s = s.max(0.3 + 0.7 * v.ln_1p() / top.ln_1p());
        }
        s
    }

    fn candidates(&self, u: &User, before: &[String]) -> Counts {
        let (p2, p1) = match before.len() {
            0 => ("", START),
            1 => (START, before[0].as_str()),
            n => (before[n - 2].as_str(), before[n - 1].as_str()),
        };
        let mut s = Counts::new();
        if !p2.is_empty() {
            let k = format!("{p2} {p1}");
            share(&mut s, u.trigrams.get(&k), 6.0, 1.0);
            share(&mut s, self.seed_t.get(&k), 3.0, 5.0);
        }
        share(&mut s, u.bigrams.get(p1), 2.0, 2.0);
        share(&mut s, self.seed_b.get(p1), 1.0, 8.0);
        share(&mut s, self.big.get(p1), 0.8, 0.0);
        s
    }

    /// The word most likely to come after the given sentence words ("" if unsure).
    pub fn next(&self, before: &[String]) -> String {
        if before.is_empty() {
            return String::new();
        }
        let u = self.user.read().unwrap_or_else(|e| e.into_inner());
        let (w, score) = best(&self.candidates(&u, before), |_| true);
        if score < 0.08 {
            return String::new();
        }
        self.show(&w)
    }

    /// The missing tail of the word being typed ("" if nothing fits).
    pub fn complete(&self, before: &[String], partial: &str) -> String {
        let p = partial.to_lowercase();
        let longer = |w: &str| w.len() > p.len() && w.starts_with(p.as_str());
        let u = self.user.read().unwrap_or_else(|e| e.into_inner());
        let (mut w, score) = best(&self.candidates(&u, before), longer);
        if score < 0.02 {
            if p.chars().count() < 3 {
                return String::new();
            }
            w = self.vocab.iter().find(|v| longer(v)).cloned().unwrap_or_default();
        }
        if w.is_empty() {
            return String::new();
        }
        w[p.len()..].to_string()
    }

    /// The writer's own learned counts, as JSON.
    pub fn export(&self) -> String {
        let u = self.user.read().unwrap_or_else(|e| e.into_inner());
        serde_json::to_string(&*u).unwrap_or_default()
    }

    /// Restores counts written by `export`.
    pub fn import(&self, json: &str) -> Result<(), serde_json::Error> {
        let saved: User = serde_json::from_str(json)?;
        *self.user.write().unwrap_or_else(|e| e.into_inner()) = saved;
        Ok(())
    }

    /// The word as it should be shown: a proper noun's capital kept, "I" always capitalised.
    fn show(&self, w: &str) -> String {
        if let Some(d) = self.display.get(w) {
            if w == "i" || self.uni.get(w).copied().unwrap_or(0.0) < 5e7 {
                return d.clone();
            }
        }
        if matches!(w, "i'm" | "i'll" | "i've" | "i'd") {
            return format!("I{}", &w[1..]);
        }
        w.to_string()
    }
}

/// Splits text into sentences of lower-cased words, as Inkpad's model trained on them.
pub fn sentences(text: &str) -> Vec<Vec<String>> {
    fn flush(w: &mut String, cur: &mut Vec<String>) {
        let s = w.trim_matches('\'').to_lowercase();
        if !s.is_empty() {
            cur.push(s);
        }
        w.clear();
    }
    let mut all = Vec::new();
    let mut cur: Vec<String> = Vec::new();
    let mut w = String::new();
    for r in text.chars() {
        if r.is_alphabetic() || r == '\'' {
            w.push(r);
        } else if r == '’' {
            w.push('\'');
        } else if ".!?\n;:".contains(r) {
            flush(&mut w, &mut cur);
            if !cur.is_empty() {
                all.push(std::mem::take(&mut cur));
            }
        } else {
            flush(&mut w, &mut cur);
        }
    }
    flush(&mut w, &mut cur);
    if !cur.is_empty() {
        all.push(cur);
    }
    all
}

fn bump(m: &mut HashMap<String, Counts>, k: &str, w: &str) {
    *m.entry(k.to_string()).or_default().entry(w.to_string()).or_insert(0.0) += 1.0;
}

fn train(b: &mut HashMap<String, Counts>, t: &mut HashMap<String, Counts>, s: &[String]) {
    let (mut p2, mut p1) = ("", START);
    for w in s {
        bump(b, p1, w);
        if !p2.is_empty() {
            bump(t, &format!("{p2} {p1}"), w);
        }
        p2 = p1;
        p1 = w.as_str();
    }
}

/// Adds `weight` times each count's share of its total (with `smooth` added to the total).
fn share(dst: &mut Counts, c: Option<&Counts>, weight: f64, smooth: f64) {
    let Some(c) = c else { return };
    let total = smooth + c.values().sum::<f64>();
    for (w, v) in c {
        *dst.entry(w.clone()).or_insert(0.0) += weight * v / total;
    }
}

/// The highest-scoring word that passes `ok`, ties going to the smaller word.
fn best(s: &Counts, ok: impl Fn(&str) -> bool) -> (String, f64) {
    let mut w = String::new();
    let mut top = 0.0_f64;
    for (k, &v) in s {
        if (v > top || (v == top && k.as_str() < w.as_str())) && ok(k) {
            w = k.clone();
            top = v;
        }
    }
    (w, top)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model() -> Model {
        let words = "thank\t90000\nyou\t900000\nlooking\t50000\nforward\t40000\nphone\t30000\nhello\t60000";
        Model::new(words, "thank\tyou:900\nyou\tfor:100\nlooking\tforward:500\nforward\tto:300", "I am looking forward to it. Thank you for coming.")
    }

    fn words(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn next_follows_the_bigrams() {
        let m = model();
        assert_eq!(m.next(&words("thank")), "you");
        assert_eq!(m.next(&words("i am looking")), "forward");
        assert_eq!(m.next(&[]), "");
    }

    #[test]
    fn complete_extends_the_partial_word() {
        let m = model();
        assert_eq!(m.complete(&words("thank"), "yo"), "u");
        assert_eq!(m.complete(&[], "hel"), "lo");
        assert_eq!(m.complete(&[], "he"), "");
    }

    #[test]
    fn learning_persists_and_reloads() {
        let a = model();
        for _ in 0..3 {
            a.learn(&words("my favourite"), "jollof");
        }
        assert_eq!(a.next(&words("my favourite")), "jollof");
        let b = model();
        b.import(&a.export()).unwrap();
        assert_eq!(b.complete(&words("my favourite"), "jo"), "llof");
    }

    #[test]
    fn context_takes_the_current_sentence() {
        assert_eq!(context("Hello there. I Am"), vec!["i", "am"]);
        assert_eq!(context("one; two, three"), vec!["two", "three"]);
    }
}
