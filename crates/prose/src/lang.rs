use english::is_word_char;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lang {
    En,
    Ru,
    De,
    Fr,
    Es,
    It,
    Pt,
}

impl Lang {
    pub const ALL: [Lang; 7] = [Lang::En, Lang::Ru, Lang::De, Lang::Fr, Lang::Es, Lang::It, Lang::Pt];

    /// ISO 639-1.
    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Ru => "ru",
            Lang::De => "de",
            Lang::Fr => "fr",
            Lang::Es => "es",
            Lang::It => "it",
            Lang::Pt => "pt",
        }
    }

    /// `word` must be lowercase.
    pub fn is_common(self, word: &str) -> bool {
        self.markers().contains(&word)
    }

    /// Each must be rare in the other languages' running text.
    fn markers(self) -> &'static [&'static str] {
        match self {
            Lang::En => &["the", "and", "of", "to", "is", "that", "it", "was", "for", "you", "he", "with", "on", "as", "his", "but", "they", "not", "this", "have"],
            Lang::Ru => &["и", "в", "не", "на", "я", "что", "он", "с", "как", "это", "по", "но", "она", "к", "его", "из", "у", "же", "так", "было"],
            Lang::De => &["der", "die", "und", "das", "ist", "nicht", "ich", "es", "zu", "ein", "eine", "den", "mit", "sich", "auf", "dem", "auch", "sie", "war", "wie"],
            Lang::Fr => &["le", "les", "et", "des", "est", "une", "du", "que", "qui", "dans", "pas", "pour", "ne", "ce", "il", "je", "sur", "au", "avec", "mais"],
            Lang::Es => &["el", "los", "las", "y", "que", "en", "una", "es", "por", "con", "no", "se", "del", "lo", "para", "su", "al", "como", "pero", "muy"],
            Lang::It => &["il", "di", "che", "e", "è", "un", "una", "per", "non", "del", "della", "con", "sono", "ma", "gli", "nel", "si", "lo", "anche", "come"],
            Lang::Pt => &["o", "os", "de", "que", "e", "do", "da", "em", "um", "uma", "não", "é", "com", "para", "se", "por", "mais", "dos", "como", "mas"],
        }
    }
}

const MIN_HITS: usize = 3;

/// `None` when too few marker words are found. Cyrillic text is always Russian.
pub fn detect(text: &str) -> Option<Lang> {
    let mut hits = [0usize; 7];
    let mut cyrillic = 0usize;
    let mut latin = 0usize;
    for word in text.split(|c: char| !is_word_char(c)).filter(|w| !w.is_empty()) {
        let w = word.to_lowercase();
        for (i, lang) in Lang::ALL.iter().enumerate() {
            if lang.markers().contains(&w.as_str()) {
                hits[i] += 1;
            }
        }
        match w.chars().next() {
            Some(c) if ('\u{400}'..='\u{4ff}').contains(&c) => cyrillic += 1,
            Some(c) if c.is_alphabetic() => latin += 1,
            _ => {}
        }
    }
    if cyrillic > latin {
        return (hits[1] >= MIN_HITS).then_some(Lang::Ru);
    }
    let (best, n) = Lang::ALL.iter().zip(hits).filter(|(l, _)| **l != Lang::Ru).max_by_key(|(_, n)| *n)?;
    (n >= MIN_HITS).then_some(*best)
}

/// Every language the app can be told a text is in (dsky-25vo): BCP 47 primary tags, the seven
/// prose reads first. Hyphenation, typing and export take them from here.
pub const CODES: [&str; 41] = [
    "en", "ru", "de", "fr", "es", "it", "pt", "uk", "be", "bg", "sr", "pl", "cs", "sk", "sl", "hr", "hu", "ro", "lt", "lv", "et", "nl", "sv", "da", "nb", "fi", "tr", "ca", "id",
    "vi", "el", "he", "ar", "hy", "ka", "hi", "th", "ko", "ja", "zh", "la",
];

/// `pt-BR`, `PL`, `zh_Hant` → the table's own code.
pub fn code(tag: &str) -> Option<&'static str> {
    let primary = tag.trim().split(['-', '_']).next().unwrap_or("").to_lowercase();
    let primary = if primary == "no" || primary == "nn" { "nb".to_string() } else { primary };
    CODES.iter().copied().find(|c| *c == primary)
}

impl Lang {
    /// One of the seven, by its code.
    pub fn from_code(tag: &str) -> Option<Lang> {
        let c = code(tag)?;
        Lang::ALL.into_iter().find(|l| l.code() == c)
    }
}

/// The rules typing follows for a language (quotes, the dialogue dash, sentence starts): its own,
/// or the nearest of the seven's. Cyrillic languages write « » and dialogue as Russian does;
/// Central Europe opens its quotes low, as German does; the rest takes English's quotes.
pub fn typing_lang(tag: &str) -> Lang {
    if let Some(l) = Lang::from_code(tag) {
        return l;
    }
    match code(tag) {
        Some("uk" | "be" | "bg" | "sr") => Lang::Ru,
        Some("pl" | "cs" | "sk" | "sl" | "hr" | "hu" | "ro" | "lt" | "lv" | "et") => Lang::De,
        _ => Lang::En,
    }
}

/// The text's language as a code, more than the seven (dsky-25vo): a script tells most (Greek,
/// Hebrew, Arabic, Armenian, Georgian, Devanagari, Thai, Korean, Japanese, Chinese), Cyrillic and
/// Latin letters only some languages have tell more (і ї є ґ Ukrainian, ł ą ę Polish, ř ě Czech…),
/// then the seven's common words. `None` when it can't tell.
pub fn detect_code(text: &str) -> Option<&'static str> {
    let mut scripts: [usize; 11] = [0; 11];
    const SCRIPT: [&str; 11] = ["el", "he", "ar", "hy", "ka", "hi", "th", "ko", "ja", "zh", "cyr"];
    let mut letters = 0usize;
    let mut marks: std::collections::HashMap<&'static str, usize> = std::collections::HashMap::new();
    for c in text.chars().filter(|c| c.is_alphabetic()) {
        letters += 1;
        let k = match c as u32 {
            0x0370..=0x03FF | 0x1F00..=0x1FFF => Some(0),
            0x0590..=0x05FF => Some(1),
            0x0600..=0x06FF | 0x0750..=0x077F => Some(2),
            0x0530..=0x058F => Some(3),
            0x10A0..=0x10FF => Some(4),
            0x0900..=0x097F => Some(5),
            0x0E00..=0x0E7F => Some(6),
            0xAC00..=0xD7AF | 0x1100..=0x11FF | 0x3130..=0x318F => Some(7),
            0x3040..=0x30FF => Some(8),
            0x4E00..=0x9FFF | 0x3400..=0x4DBF => Some(9),
            0x0400..=0x04FF => Some(10),
            _ => None,
        };
        if let Some(k) = k {
            scripts[k] += 1;
        }
        let l = c.to_lowercase().next().unwrap_or(c);
        let tell = match l {
            'і' | 'ї' | 'є' | 'ґ' => Some("uk"),
            'ў' => Some("be"),
            'ђ' | 'ћ' | 'џ' | 'љ' | 'њ' | 'ј' => Some("sr"),
            'ł' | 'ą' | 'ę' | 'ś' | 'ź' | 'ż' | 'ń' => Some("pl"),
            'ř' | 'ě' | 'ů' => Some("cs"),
            'ő' | 'ű' => Some("hu"),
            'ș' | 'ț' | 'ă' => Some("ro"),
            'ğ' | 'ı' => Some("tr"),
            'ø' | 'æ' => Some("nb"),
            'å' => Some("sv"),
            _ => None,
        };
        if let Some(t) = tell {
            *marks.entry(t).or_default() += 1;
        }
    }
    if letters == 0 {
        return None;
    }
    // Kana beside Chinese characters is Japanese.
    if scripts[8] > 0 && scripts[8] + scripts[9] >= letters / 3 {
        return Some("ja");
    }
    let (k, n) = scripts.iter().enumerate().max_by_key(|(_, n)| **n)?;
    if *n * 2 > letters && k < 10 {
        return Some(SCRIPT[k]);
    }
    let best = marks.iter().max_by_key(|(c, n)| (**n, std::cmp::Reverse(**c))).map(|(c, n)| (*c, *n));
    let cyrillic = *n * 2 > letters && k == 10;
    match best {
        Some((c, n)) if n >= 3 && cyrillic == matches!(c, "uk" | "be" | "sr") => {
            return Some(match c {
                // Danish and Norwegian share ø and æ: Danish writes af, Norwegian av.
                "nb" if text.split_whitespace().filter(|w| *w == "af").count() > text.split_whitespace().filter(|w| *w == "av").count() => "da",
                // å with ä and ö is Swedish; with ø, Norwegian or Danish.
                "sv" if marks.get("nb").is_some_and(|m| *m > 0) => "nb",
                c => c,
            });
        }
        _ => {}
    }
    if let Some(l) = detect(text) {
        return Some(l.code());
    }
    let dutch = ["het", "een", "niet", "van", "zijn", "voor", "met", "ook", "maar", "dat", "wat", "geen"];
    let hits = text.split(|c: char| !c.is_alphabetic()).filter(|w| dutch.contains(&w.to_lowercase().as_str())).count();
    (hits >= MIN_HITS).then_some("nl")
}

/// A `lang:` (or `language:`) line in YAML front matter at the text's start, as Pandoc reads it.
pub fn front_matter_lang(text: &str) -> Option<&'static str> {
    let rest = text.strip_prefix("---\n").or_else(|| text.strip_prefix("---\r\n"))?;
    for line in rest.lines().take(60) {
        let line = line.trim();
        if line == "---" || line == "..." {
            return None;
        }
        if let Some(v) = line.strip_prefix("lang:").or_else(|| line.strip_prefix("language:")) {
            return code(v.trim().trim_matches(['"', '\'']));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn more_languages() {
        let d = detect_code;
        assert_eq!(d("Вона вийшла на ґанок і довго дивилася на дорогу, що їй здавалася безкінечною."), Some("uk"));
        assert_eq!(d("Я человек больной… Я злой человек. Непривлекательный я человек. Я думаю, что у меня болит печень."), Some("ru"));
        assert_eq!(d("Ἐν ἀρχῇ ἦν ὁ λόγος. Η γλώσσα μου είναι ελληνική και η ιστορία μου είναι μεγάλη."), Some("el"));
        assert_eq!(d("בראשית ברא אלוהים את השמים ואת הארץ"), Some("he"));
        assert_eq!(d("吾輩は猫である。名前はまだ無い。"), Some("ja"));
        assert_eq!(d("我们都是好朋友，今天天气很好。"), Some("zh"));
        assert_eq!(d("나는 고양이로소이다. 이름은 아직 없다."), Some("ko"));
        assert_eq!(d("Litwo! Ojczyzno moja! ty jesteś jak zdrowie. Ile cię trzeba cenić, ten tylko się dowie, kto cię stracił."), Some("pl"));
        assert_eq!(d("Příliš žluťoučký kůň úpěl ďábelské ódy, ale řekl, že tři ještě něco chtějí."), Some("cs"));
        assert_eq!(d("Het is niet zo dat een boek van zichzelf geschreven wordt, maar het helpt wel."), Some("nl"));
        assert_eq!(d("Most of the friction in writing comes from choosing too early. You pick a word, and the sentence moves on."), Some("en"));
        assert_eq!(d("Keep the Words"), None);
    }

    #[test]
    fn codes_and_typing() {
        assert_eq!(code("pt-BR"), Some("pt"));
        assert_eq!(code("no"), Some("nb"));
        assert_eq!(code("xx"), None);
        assert_eq!(typing_lang("uk"), Lang::Ru);
        assert_eq!(typing_lang("pl"), Lang::De);
        assert_eq!(typing_lang("sv"), Lang::En);
        assert_eq!(typing_lang("fr"), Lang::Fr);
    }

    #[test]
    fn front_matter() {
        assert_eq!(front_matter_lang("---\ntitle: A\nlang: uk-UA\n---\nТекст"), Some("uk"));
        assert_eq!(front_matter_lang("---\nlang: \"pl\"\n---\n"), Some("pl"));
        assert_eq!(front_matter_lang("---\ntitle: A\n---\nlang: de"), None, "only inside the front matter");
        assert_eq!(front_matter_lang("lang: de"), None);
    }

    #[test]
    fn languages() {
        assert_eq!(detect("Most of the friction in writing comes from choosing too early. You pick a word, and the sentence moves on."), Some(Lang::En));
        assert_eq!(detect("Я человек больной… Я злой человек. Непривлекательный я человек. Я думаю, что у меня болит печень."), Some(Lang::Ru));
        assert_eq!(detect("Die meisten Schwierigkeiten beim Schreiben kommen daher, dass man sich zu früh entscheidet und es nicht merkt."), Some(Lang::De));
        assert_eq!(detect("La plupart des difficultés de l’écriture viennent de ce que l’on choisit trop tôt, et il ne le sait pas."), Some(Lang::Fr));
        assert_eq!(detect("La mayor parte de la fricción en la escritura viene de elegir demasiado pronto, y no se nota para nada."), Some(Lang::Es));
        assert_eq!(detect("La maggior parte della fatica nella scrittura viene dal scegliere troppo presto, e non si vede per niente."), Some(Lang::It));
        assert_eq!(detect("A maior parte do atrito na escrita vem de escolher cedo demais, e não se percebe isso com o tempo."), Some(Lang::Pt));
    }

    #[test]
    fn too_little_to_say() {
        assert_eq!(detect(""), None);
        assert_eq!(detect("Keep the Words"), None);
        assert_eq!(detect("Записки"), None);
        assert_eq!(detect("12 345 — 678"), None);
    }
}
