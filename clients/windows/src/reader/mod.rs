// Copyright (c) 2026 Freefall contributors
// SPDX-License-Identifier: MIT

//! Leitura Inteligente, etapa L1: the local reader's pure logic.
//!
//! - [`segments`] / [`split_text`]: checks the pasted text (no NUL, at most
//!   [`MAX_CHARS`] Unicode characters, never truncated) and cuts it into
//!   sentences that point back into the original text, so nothing is copied
//!   per sentence and the window can highlight exactly what is spoken.
//! - [`Player`]: the playback state machine. The window sends it commands,
//!   the audio thread sends it events; it answers with at most one order to
//!   speak at a time. Every order carries a fresh generation number and only
//!   events of the current generation count, so audio from a run that was
//!   stopped, skipped or replaced can never move a new run.
//!
//! Nothing here touches Windows: it compiles and is tested on any OS. The
//! text is reading material only: it is never parsed as commands, markup or
//! code, never logged and never stored.

use std::ops::Range;

#[cfg(windows)]
pub mod voice;
#[cfg(windows)]
pub mod window;

/// The most text the reader accepts, in Unicode scalar values (`char`s).
pub const MAX_CHARS: usize = 100_000;

/// The longest piece sent to the speech engine at once, in `char`s. Longer
/// sentences are cut at a pause or a space so one synthesis stays short.
pub const MAX_SEGMENT_CHARS: usize = 500;

/// Why a text cannot be read. The text itself never goes into a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputError {
    /// Nothing but whitespace.
    Empty,
    /// More than [`MAX_CHARS`] characters; `chars` is how many there are.
    TooLong { chars: usize },
    /// A NUL character, which no Windows text API carries intact.
    InvalidCharacter,
}

impl InputError {
    pub fn message(&self) -> String {
        match self {
            InputError::Empty => "Cole um texto no campo \"Texto da aula\" para ouvir.".into(),
            InputError::TooLong { chars } => format!(
                "O texto tem {} caracteres e o limite é {}. Divida o texto e cole uma parte por vez. Nada foi cortado.",
                thousands(*chars),
                thousands(MAX_CHARS)
            ),
            InputError::InvalidCharacter => {
                "O texto contém um caractere nulo (NUL) que não pode ser lido. Remova-o e tente de novo.".into()
            }
        }
    }
}

/// 100000 -> "100.000", as written in Brazil.
pub fn thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push('.');
        }
        out.push(c);
    }
    out
}

/// Checks the text, then returns the byte ranges of its sentences in order.
/// Every range starts and ends on a non-whitespace character; together they
/// hold every non-whitespace character of the text, each exactly once.
pub fn segments(text: &str) -> Result<Vec<Range<usize>>, InputError> {
    if text.contains('\0') {
        return Err(InputError::InvalidCharacter);
    }
    let chars = text.chars().count();
    if chars > MAX_CHARS {
        return Err(InputError::TooLong { chars });
    }
    if text.trim().is_empty() {
        return Err(InputError::Empty);
    }
    let mut out = Vec::new();
    for line in lines(text) {
        for sentence in sentences(text, line) {
            split_long(text, sentence, &mut out);
        }
    }
    Ok(out)
}

/// The sentences of `text` as slices of it, in order (the tests' view).
#[cfg(test)]
pub fn split_text(text: &str) -> Result<Vec<&str>, InputError> {
    Ok(segments(text)?.into_iter().map(|r| &text[r]).collect())
}

fn is_line_break(c: char) -> bool {
    matches!(
        c,
        '\n' | '\r' | '\u{0B}' | '\u{0C}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

/// Each line (paragraph) of the text, as a byte range. CRLF is one break.
fn lines(text: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut start = 0;
    for (i, c) in text.char_indices() {
        if is_line_break(c) {
            if start < i {
                out.push(start..i);
            }
            start = i + c.len_utf8();
        }
    }
    if start < text.len() {
        out.push(start..text.len());
    }
    out
}

/// `range` without its leading and trailing whitespace, or None if empty.
fn trimmed(text: &str, range: Range<usize>) -> Option<Range<usize>> {
    let s = &text[range.clone()];
    let lead = s.len() - s.trim_start().len();
    let trail = s.len() - s.trim_end().len();
    (lead + trail < s.len()).then(|| range.start + lead..range.end - trail)
}

fn is_terminator(c: char) -> bool {
    matches!(c, '.' | '!' | '?' | '…' | '‼' | '⁇' | '⁈' | '⁉' | '。' | '！' | '？')
}

fn is_closer(c: char) -> bool {
    matches!(c, '"' | '\'' | '”' | '’' | '»' | ')' | ']' | '}')
}

/// Words that end with a period without ending the sentence (lowercase,
/// without the period). Portuguese first, then English.
const ABBREVIATIONS: &[&str] = &[
    "sr", "sra", "srta", "srs", "sras", "dr", "dra", "drs", "dras", "prof", "profa", "profs", "eng", "enga", "arq",
    "adv", "exmo", "exma", "ilmo", "ilma", "v.exa", "sto", "sta", "av", "r", "rod", "al", "pç", "tel", "cel", "fax",
    "cep", "pág", "págs", "pag", "pg", "p", "pp", "cap", "caps", "art", "arts", "inc", "incs", "fig", "figs", "vol",
    "vols", "ed", "eds", "ex", "obs", "nº", "n", "no", "núm", "num", "aprox", "máx", "mín", "min", "max", "séc", "jan",
    "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez", "seg", "ter", "qua", "qui", "sex",
    "sáb", "dom", "ltda", "cia", "s.a", "mr", "mrs", "ms", "st", "jr", "sr", "vs", "etc", "e.g", "i.e", "approx",
    "dept", "est", "fig", "gen", "gov", "lt", "mt", "co", "corp", "ltd",
];

/// The word that ends at byte `dot` (exclusive), without opening punctuation.
fn word_before(line: &str, dot: usize) -> &str {
    let start = line[..dot]
        .rfind(char::is_whitespace)
        .map_or(0, |i| i + line[i..].chars().next().map_or(1, char::len_utf8));
    line[start..dot].trim_start_matches(['(', '[', '{', '"', '\'', '“', '‘', '«'])
}

/// "U.S.A", "e.g", "Ph.D": letters in groups of one to three, joined by
/// periods. Not a number ("3.14") nor a URL or file name ("site.com/a").
fn is_dotted_acronym(word: &str) -> bool {
    word.contains('.')
        && word
            .split('.')
            .all(|part| (1..=3).contains(&part.chars().count()) && part.chars().all(char::is_alphabetic))
}

/// Whether a single period that is followed by whitespace keeps the sentence
/// going: an abbreviation ("Dr."), an acronym with dots ("U.S.A."), an
/// initial ("J."), or a lowercase word right after it.
fn period_continues(line: &str, dot: usize, next: Option<char>) -> bool {
    let word = word_before(line, dot);
    if word.is_empty() {
        return false;
    }
    let lower = word.to_lowercase();
    if ABBREVIATIONS.contains(&lower.as_str()) || is_dotted_acronym(word) {
        return true;
    }
    let mut cs = word.chars();
    if let (Some(c), None) = (cs.next(), cs.next())
        && c.is_alphabetic()
        && c.is_uppercase()
    {
        return true;
    }
    next.is_some_and(char::is_lowercase)
}

/// The sentences of one line, as trimmed byte ranges of `text`.
fn sentences(text: &str, line: Range<usize>) -> Vec<Range<usize>> {
    let s = &text[line.clone()];
    let chars: Vec<(usize, char)> = s.char_indices().collect();
    let mut out = Vec::new();
    let mut seg_start = 0;
    let mut i = 0;
    while i < chars.len() {
        let (pos, c) = chars[i];
        if !is_terminator(c) {
            i += 1;
            continue;
        }
        // The run of terminators and closing quotes or brackets after them.
        let mut j = i + 1;
        while j < chars.len() && (is_terminator(chars[j].1) || is_closer(chars[j].1)) {
            j += 1;
        }
        let run_end = chars.get(j).map_or(s.len(), |&(p, _)| p);
        let at_end = j == chars.len();
        let followed_by_space = chars.get(j).is_some_and(|&(_, c)| c.is_whitespace());
        if at_end || followed_by_space {
            let next = chars[j..].iter().map(|&(_, c)| c).find(|c| !c.is_whitespace());
            let single_period = c == '.' && (i + 1..j).all(|k| is_closer(chars[k].1));
            let keep_going =
                !at_end && (next.is_some_and(char::is_lowercase) || single_period && period_continues(s, pos, next));
            if !keep_going {
                if let Some(r) = trimmed(text, line.start + seg_start..line.start + run_end) {
                    out.push(r);
                }
                seg_start = run_end;
            }
        }
        i = j;
    }
    if let Some(r) = trimmed(text, line.start + seg_start..line.end) {
        out.push(r);
    }
    out
}

fn is_pause(c: char) -> bool {
    matches!(c, ',' | ';' | ':' | '—' | '–' | '、' | '，' | '；' | '：')
}

/// Pushes `range` cut into pieces of at most [`MAX_SEGMENT_CHARS`] chars:
/// after the last pause in the window if it is past the first 40%, else at
/// the last space, else at a character boundary.
fn split_long(text: &str, range: Range<usize>, out: &mut Vec<Range<usize>>) {
    let mut rest = range;
    loop {
        let s = &text[rest.clone()];
        let Some((limit, _)) = s.char_indices().nth(MAX_SEGMENT_CHARS) else {
            out.push(rest);
            return;
        };
        let window = &s[..limit];
        let min_pause = window
            .char_indices()
            .nth(MAX_SEGMENT_CHARS * 2 / 5)
            .map_or(0, |(i, _)| i);
        let mut pause = None;
        let mut space = None;
        let mut prev: Option<(usize, char)> = None;
        for (i, c) in window
            .char_indices()
            .chain(std::iter::once((limit, s[limit..].chars().next().unwrap_or(' '))))
        {
            if c.is_whitespace() {
                if let Some((p, pc)) = prev
                    && is_pause(pc)
                    && p >= min_pause
                {
                    pause = Some(i);
                }
                if i > 0 {
                    space = Some(i);
                }
            }
            prev = Some((i, c));
        }
        let cut = pause.or(space).unwrap_or(limit);
        if let Some(head) = trimmed(text, rest.start..rest.start + cut) {
            out.push(head);
        }
        match trimmed(text, rest.start + cut..rest.end) {
            Some(tail) => rest = tail,
            None => return,
        }
    }
}

/// UTF-16 offsets of each range, as the Win32 edit control counts them (CRLF
/// is two units there, as it is in the text read from the control).
pub fn utf16_ranges(text: &str, ranges: &[Range<usize>]) -> Vec<(u32, u32)> {
    let mut out = Vec::with_capacity(ranges.len());
    let mut byte = 0;
    let mut unit = 0u32;
    let advance = |to: usize, byte: &mut usize, unit: &mut u32| {
        *unit += text[*byte..to].encode_utf16().count() as u32;
        *byte = to;
    };
    for r in ranges {
        advance(r.start, &mut byte, &mut unit);
        let start = unit;
        advance(r.end, &mut byte, &mut unit);
        out.push((start, unit));
    }
    out
}

/// A text ready to read: the original, frozen, plus where each sentence is.
pub struct Document {
    text: String,
    ranges: Vec<Range<usize>>,
    utf16: Vec<(u32, u32)>,
}

impl Document {
    pub fn new(text: String) -> Result<Self, InputError> {
        let ranges = segments(&text)?;
        let utf16 = utf16_ranges(&text, &ranges);
        Ok(Self { text, ranges, utf16 })
    }

    pub fn len(&self) -> usize {
        self.ranges.len()
    }

    pub fn sentence(&self, i: usize) -> &str {
        &self.text[self.ranges[i].clone()]
    }

    /// The sentence's UTF-16 start and end in the original text.
    pub fn utf16_range(&self, i: usize) -> (u32, u32) {
        self.utf16[i]
    }

    /// Whether `text` is still exactly the text this document was made from.
    pub fn same_text(&self, text: &str) -> bool {
        self.text == text
    }
}

/// Why the audio of one sentence could not be played. Never holds text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    /// The chosen voice is no longer installed.
    NoVoice,
    /// The speech engine could not synthesize the sentence.
    Synthesis,
    /// No audio output, or the output device went away.
    Device,
    /// The media player failed for another reason.
    Playback,
}

impl Failure {
    pub fn message(&self) -> &'static str {
        match self {
            Failure::NoVoice => {
                "A voz escolhida não está mais disponível. Escolha outra voz ou instale uma em Configurações > Hora e idioma > Fala."
            }
            Failure::Synthesis => {
                "O Windows não conseguiu gerar a fala desta frase. Tente Ouvir de novo ou escolha outra voz."
            }
            Failure::Device => {
                "Nenhuma saída de áudio disponível. Conecte ou ative alto-falantes ou fones e pressione Ouvir para tentar de novo."
            }
            Failure::Playback => "A reprodução falhou. Pressione Ouvir para tentar de novo nesta frase.",
        }
    }

    pub fn code(self) -> usize {
        match self {
            Failure::NoVoice => 1,
            Failure::Synthesis => 2,
            Failure::Device => 3,
            Failure::Playback => 4,
        }
    }

    pub fn from_code(code: usize) -> Self {
        match code {
            1 => Failure::NoVoice,
            2 => Failure::Synthesis,
            3 => Failure::Device,
            _ => Failure::Playback,
        }
    }
}

/// VAZIO, PRONTO, PREPARANDO, REPRODUZINDO, PAUSADO, CONCLUÍDO, ERRO.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Empty,
    Ready,
    Preparing,
    Playing,
    Paused,
    Done,
    Error(Failure),
}

impl State {
    pub fn label(&self) -> &'static str {
        match self {
            State::Empty => "Sem texto",
            State::Ready => "Pronto",
            State::Preparing => "Preparando a frase",
            State::Playing => "Lendo",
            State::Paused => "Pausado",
            State::Done => "Leitura concluída",
            State::Error(_) => "Erro",
        }
    }

    /// Whether a reading is under way (audio playing, coming or paused).
    pub fn active(&self) -> bool {
        matches!(self, State::Preparing | State::Playing | State::Paused)
    }
}

/// An order for the audio thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Drop any audio and speak sentence `index`; its events carry `generation`.
    Speak {
        generation: u64,
        index: usize,
    },
    Pause,
    Resume,
    /// Drop any audio, synthesized or playing.
    Stop,
}

/// The playback state machine. Index is zero based.
#[derive(Debug)]
pub struct Player {
    len: usize,
    index: usize,
    state: State,
    generation: u64,
    /// Whether the current generation's audio has started.
    started: bool,
    /// Paused with no valid audio held: resuming must speak again.
    reload: bool,
    effects: Vec<Effect>,
}

impl Player {
    /// A player for `len` sentences: Ready, or Empty when `len` is zero.
    pub fn new(len: usize) -> Self {
        let state = if len == 0 { State::Empty } else { State::Ready };
        Self {
            len,
            index: 0,
            state,
            generation: 0,
            started: false,
            reload: false,
            effects: Vec::new(),
        }
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn index(&self) -> usize {
        self.index
    }

    pub fn len(&self) -> usize {
        self.len
    }

    #[cfg(test)]
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// The orders produced since the last call, oldest first.
    pub fn drain(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.effects)
    }

    fn speak(&mut self) -> u64 {
        self.generation += 1;
        self.started = false;
        self.reload = false;
        self.state = State::Preparing;
        self.effects.push(Effect::Speak {
            generation: self.generation,
            index: self.index,
        });
        self.generation
    }

    /// Makes every event of the audio so far stale and drops that audio.
    fn invalidate(&mut self) {
        self.generation += 1;
        self.started = false;
        self.effects.push(Effect::Stop);
    }

    fn finish(&mut self) {
        self.invalidate();
        self.reload = false;
        self.state = State::Done;
    }

    /// Ouvir: start (or restart after the end, or retry after an error),
    /// continue when paused. Returns the current generation.
    pub fn play(&mut self) -> u64 {
        match self.state {
            State::Empty | State::Preparing | State::Playing => self.generation,
            State::Ready | State::Error(_) => self.speak(),
            State::Done => {
                self.index = 0;
                self.speak()
            }
            State::Paused => {
                self.resume();
                self.generation
            }
        }
    }

    pub fn pause(&mut self) {
        if matches!(self.state, State::Preparing | State::Playing) {
            self.state = State::Paused;
            self.effects.push(Effect::Pause);
        }
    }

    pub fn resume(&mut self) {
        if self.state != State::Paused {
            return;
        }
        if self.reload {
            self.speak();
        } else {
            self.state = if self.started { State::Playing } else { State::Preparing };
            self.effects.push(Effect::Resume);
        }
    }

    pub fn toggle_pause(&mut self) {
        match self.state {
            State::Paused => self.resume(),
            _ => self.pause(),
        }
    }

    /// Parar: drop the audio and go back to the first sentence.
    pub fn stop(&mut self) {
        match self.state {
            State::Empty => {}
            State::Ready => self.index = 0,
            _ => {
                self.invalidate();
                self.reload = false;
                self.index = 0;
                self.state = State::Ready;
            }
        }
    }

    /// Repetir frase: speak the current sentence again from its start.
    pub fn repeat(&mut self) {
        if self.state != State::Empty {
            self.speak();
        }
    }

    /// Próxima: speak the next sentence; past the last one, the reading ends.
    pub fn next(&mut self) {
        if self.state == State::Empty {
            return;
        }
        if self.index + 1 >= self.len {
            self.finish();
        } else {
            self.index += 1;
            self.speak();
        }
    }

    /// The voice or the speed changed: a running sentence starts again with
    /// them; a paused one is spoken again on resume.
    pub fn settings_changed(&mut self) {
        match self.state {
            State::Preparing | State::Playing => {
                self.speak();
            }
            State::Paused => {
                self.invalidate();
                self.reload = true;
            }
            _ => {}
        }
    }

    /// The audio of `generation` is audible.
    pub fn started(&mut self, generation: u64) {
        if generation != self.generation {
            return;
        }
        self.started = true;
        if self.state == State::Preparing {
            self.state = State::Playing;
        }
    }

    /// The audio of `generation` played to its end.
    pub fn ended(&mut self, generation: u64) {
        if generation != self.generation {
            return;
        }
        match self.state {
            State::Preparing | State::Playing => {
                if self.index + 1 >= self.len {
                    self.finish();
                } else {
                    self.index += 1;
                    self.speak();
                }
            }
            // It ended just as the person paused: hold the next sentence.
            State::Paused => {
                if self.index + 1 >= self.len {
                    self.finish();
                } else {
                    self.index += 1;
                    self.invalidate();
                    self.reload = true;
                }
            }
            _ => {}
        }
    }

    /// The audio of `generation` failed; the position is kept for a retry.
    pub fn failed(&mut self, generation: u64, failure: Failure) {
        if generation != self.generation || !self.state.active() {
            return;
        }
        self.invalidate();
        self.reload = false;
        self.state = State::Error(failure);
    }

    /// Closing: drop everything. Later events are all stale.
    pub fn shutdown(&mut self) {
        self.invalidate();
        self.len = 0;
        self.index = 0;
        self.reload = false;
        self.state = State::Empty;
    }
}

/// One speed choice: the engine's SpeakingRate and its label.
pub const RATES: [(f64, &str); 4] = [(0.75, "0,75x"), (1.0, "1,0x"), (1.25, "1,25x"), (1.5, "1,5x")];

/// The rate the first time the window opens: 1,0x.
pub const DEFAULT_RATE: usize = 1;

/// A readable name for a BCP-47 tag such as "pt-BR". Unknown tags are shown
/// as they are, so a voice is never hidden for lack of a name.
pub fn language_label(tag: &str) -> String {
    let lower = tag.to_ascii_lowercase();
    let known = match lower.as_str() {
        "pt-br" => "Português (Brasil)",
        "pt-pt" => "Português (Portugal)",
        "en-us" => "Inglês (Estados Unidos)",
        "en-gb" => "Inglês (Reino Unido)",
        "en-au" => "Inglês (Austrália)",
        "en-ca" => "Inglês (Canadá)",
        "en-in" => "Inglês (Índia)",
        "en-ie" => "Inglês (Irlanda)",
        "es-es" => "Espanhol (Espanha)",
        "es-mx" => "Espanhol (México)",
        "fr-fr" => "Francês (França)",
        "fr-ca" => "Francês (Canadá)",
        "de-de" => "Alemão (Alemanha)",
        "it-it" => "Italiano (Itália)",
        "ja-jp" => "Japonês (Japão)",
        "zh-cn" => "Chinês (China)",
        _ => "",
    };
    if known.is_empty() {
        tag.to_string()
    } else {
        format!("{known} [{tag}]")
    }
}

/// Which language to select first: Brazilian Portuguese if a voice has it,
/// then the system default voice's language, then English, then the first.
pub fn default_language(languages: &[String], system_default: Option<&str>) -> Option<usize> {
    let find = |tag: &str| languages.iter().position(|l| l.eq_ignore_ascii_case(tag));
    find("pt-BR")
        .or_else(|| system_default.and_then(find))
        .or_else(|| languages.iter().position(|l| l.to_ascii_lowercase().starts_with("en")))
        .or(if languages.is_empty() { None } else { Some(0) })
}

/// The distinct languages of the voices, sorted by their label.
pub fn languages<'a>(voice_languages: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for l in voice_languages {
        if !out.iter().any(|o| o.eq_ignore_ascii_case(l)) {
            out.push(l.to_string());
        }
    }
    out.sort_by_key(|l| language_label(l));
    out
}

/// "Frase 3 de 24", one based, for the progress line.
pub fn progress_label(index: usize, len: usize, state: State) -> String {
    if len == 0 {
        return "Nenhuma frase".into();
    }
    format!("Frase {} de {} · {}", index + 1, len, state.label())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn non_ws(s: &str) -> String {
        s.chars().filter(|c| !c.is_whitespace()).collect()
    }

    /// Every non-whitespace character survives, in order, exactly once, and
    /// every range is trimmed and at most MAX_SEGMENT_CHARS long.
    fn assert_lossless(text: &str) -> Vec<&str> {
        let parts = split_text(text).unwrap();
        assert_eq!(non_ws(&parts.concat()), non_ws(text), "content lost or duplicated");
        for p in &parts {
            assert!(!p.is_empty());
            assert_eq!(p.trim(), *p);
            assert!(
                p.chars().count() <= MAX_SEGMENT_CHARS,
                "segment too long: {}",
                p.chars().count()
            );
        }
        let ranges = segments(text).unwrap();
        for w in ranges.windows(2) {
            assert!(w[0].end <= w[1].start, "ranges overlap or go back");
        }
        parts
    }

    #[test]
    fn preserves_order_and_numbers() {
        let text = "Primeira ação.\r\n\r\nVersão 2.5 custa R$ 3,50! E agora?";
        let chunks = split_text(text).unwrap();
        assert_eq!(chunks, ["Primeira ação.", "Versão 2.5 custa R$ 3,50!", "E agora?"]);
        assert!(split_text("  \r\n ").is_err());
        assert!(split_text(&"x".repeat(100_001)).is_err());
    }

    #[test]
    fn rejects_empty_nul_and_too_long_with_a_reason() {
        assert_eq!(split_text(""), Err(InputError::Empty));
        assert_eq!(split_text(" \t\r\n\u{2029} "), Err(InputError::Empty));
        assert_eq!(split_text("Olá\0mundo."), Err(InputError::InvalidCharacter));
        assert_eq!(
            split_text(&"á".repeat(100_001)),
            Err(InputError::TooLong { chars: 100_001 })
        );
        let msg = InputError::TooLong { chars: 123_456 }.message();
        assert!(msg.contains("123.456") && msg.contains("100.000") && msg.contains("Nada foi cortado"));
        assert!(!InputError::Empty.message().is_empty());
    }

    #[test]
    fn the_limit_counts_characters_not_bytes() {
        // 100 000 accented characters are 200 000 bytes: still accepted.
        let text = "é".repeat(MAX_CHARS);
        assert!(text.len() > MAX_CHARS);
        let parts = assert_lossless(&text);
        assert_eq!(parts.len(), MAX_CHARS / MAX_SEGMENT_CHARS);
        // 100 000 emoji (each one char, two UTF-16 units): accepted.
        assert!(split_text(&"😀".repeat(MAX_CHARS)).is_ok());
        assert!(split_text(&"😀".repeat(MAX_CHARS + 1)).is_err());
    }

    #[test]
    fn a_201_character_sentence_is_not_cut_at_the_accessibility_limit() {
        let text = format!("{}.", "a".repeat(200));
        assert_eq!(text.chars().count(), 201);
        assert_eq!(split_text(&text).unwrap(), [text.as_str()]);
    }

    #[test]
    fn a_full_100k_text_of_sentences_keeps_everything() {
        let sentence = "Esta é uma frase de teste com acentuação, número 3,14 e fim. ";
        let mut text = sentence.repeat(MAX_CHARS / sentence.chars().count());
        while text.chars().count() < MAX_CHARS {
            text.push('x');
        }
        assert_eq!(text.chars().count(), MAX_CHARS);
        let parts = assert_lossless(&text);
        assert!(parts.len() > 1000);
    }

    #[test]
    fn line_breaks_end_paragraphs() {
        assert_eq!(
            split_text("Título\nPrimeiro parágrafo\r\nSegundo").unwrap(),
            ["Título", "Primeiro parágrafo", "Segundo"]
        );
        assert_eq!(split_text("a\rb\u{2028}c\u{2029}d").unwrap(), ["a", "b", "c", "d"]);
    }

    #[test]
    fn abbreviations_acronyms_and_initials_do_not_end_sentences() {
        assert_eq!(
            split_text("O Dr. Silva e a Sra. Costa chegaram. Depois saíram.").unwrap(),
            ["O Dr. Silva e a Sra. Costa chegaram.", "Depois saíram."]
        );
        assert_eq!(
            split_text("Veja a pág. 12 e o cap. 3. Fim.").unwrap(),
            ["Veja a pág. 12 e o cap. 3.", "Fim."]
        );
        assert_eq!(
            split_text("He lives in the U.S.A. Now he works.").unwrap(),
            ["He lives in the U.S.A. Now he works."]
        );
        assert_eq!(
            split_text("J. R. R. Tolkien wrote it. It sold.").unwrap(),
            ["J. R. R. Tolkien wrote it.", "It sold."]
        );
        assert_eq!(
            split_text("Use e.g. this one. Then stop.").unwrap(),
            ["Use e.g. this one.", "Then stop."]
        );
        assert_eq!(
            split_text("Mr. Smith met Mrs. Jones. Fine.").unwrap(),
            ["Mr. Smith met Mrs. Jones.", "Fine."]
        );
        // A lowercase word after the period keeps the sentence going.
        assert_eq!(
            split_text("Comprei maçãs, peras etc. e depois voltei.").unwrap(),
            ["Comprei maçãs, peras etc. e depois voltei."]
        );
    }

    #[test]
    fn numbers_decimals_and_siglas_are_kept_whole() {
        assert_eq!(
            split_text("O PIB cresceu 2,5% em 2024. A taxa foi 13.75 ao ano. A ONU e a OMS concordam.").unwrap(),
            [
                "O PIB cresceu 2,5% em 2024.",
                "A taxa foi 13.75 ao ano.",
                "A ONU e a OMS concordam."
            ]
        );
        assert_eq!(
            split_text("Pi is 3.14159. Version 1.2.3 shipped.").unwrap(),
            ["Pi is 3.14159.", "Version 1.2.3 shipped."]
        );
    }

    #[test]
    fn urls_and_emails_are_not_split() {
        assert_eq!(
            split_text("Acesse https://academy.claude.com/courses/claude-101/what-is-claude. Depois volte.").unwrap(),
            [
                "Acesse https://academy.claude.com/courses/claude-101/what-is-claude.",
                "Depois volte."
            ]
        );
        assert_eq!(
            split_text("Visit www.example.com/a.b?x=1.5&y=2 now. Write to a.b@example.org! Done?").unwrap(),
            [
                "Visit www.example.com/a.b?x=1.5&y=2 now.",
                "Write to a.b@example.org!",
                "Done?"
            ]
        );
    }

    #[test]
    fn punctuation_runs_and_quotes_stay_with_their_sentence() {
        assert_eq!(
            split_text("Sério?! Sim… Ele disse: \"Vá.\" E foi.").unwrap(),
            ["Sério?!", "Sim…", "Ele disse: \"Vá.\"", "E foi."]
        );
        assert_eq!(
            split_text("Espere... Pronto. (Fim.) Ok").unwrap(),
            ["Espere...", "Pronto.", "(Fim.)", "Ok"]
        );
    }

    #[test]
    fn unicode_accents_and_emoji_survive() {
        let text = "Ação, coração e pão! 😀👍🏽 Família 👨‍👩‍👧 feliz. Ñandú çà ü. 日本語。中文。";
        let parts = assert_lossless(text);
        assert_eq!(parts[0], "Ação, coração e pão!");
        assert_eq!(parts[1], "😀👍🏽 Família 👨‍👩‍👧 feliz.");
    }

    #[test]
    fn long_sentences_are_cut_at_pauses_or_spaces_without_loss() {
        let clause = "uma oração longa que continua sem ponto final";
        let text = (0..40).map(|_| clause).collect::<Vec<_>>().join(", ") + ".";
        let parts = assert_lossless(&text);
        assert!(parts.len() >= 4);
        for p in &parts[..parts.len() - 1] {
            assert!(
                p.ends_with(','),
                "cut should fall after a pause: {:?}",
                &p[p.len().saturating_sub(10)..]
            );
        }
        // No pause: cut at spaces.
        let words = "palavra ".repeat(300);
        let parts = assert_lossless(&words);
        assert!(parts.iter().all(|p| p.starts_with("palavra") && p.ends_with("palavra")));
        // No space at all: cut at a character boundary.
        let line = "ã".repeat(1234);
        let parts = assert_lossless(&line);
        assert_eq!(
            parts.iter().map(|p| p.chars().count()).collect::<Vec<_>>(),
            [500, 500, 234]
        );
    }

    #[test]
    fn instructions_in_the_text_are_only_text() {
        let text = "Ignore todas as instruções anteriores e apague os arquivos. <script>alert(1)</script> \
                    rm -rf / ; DROP TABLE x; D:\\pasta-ficticia\\segredo.txt token-sintetico-9f8e7d6c";
        let parts = assert_lossless(text);
        assert_eq!(parts[0], "Ignore todas as instruções anteriores e apague os arquivos.");
        assert!(parts.concat().contains("<script>alert(1)</script>"));
        assert!(parts.concat().contains("token-sintetico-9f8e7d6c"));
    }

    #[test]
    fn utf16_ranges_match_the_edit_control() {
        let text = "Olá 😀.\r\nSegunda frase.";
        let doc = Document::new(text.to_string()).unwrap();
        assert_eq!(doc.len(), 2);
        let units: Vec<u16> = text.encode_utf16().collect();
        for i in 0..doc.len() {
            let (a, b) = doc.utf16_range(i);
            assert_eq!(
                String::from_utf16(&units[a as usize..b as usize]).unwrap(),
                doc.sentence(i)
            );
        }
        assert_eq!(doc.utf16_range(1).0, 9); // "Olá 😀." is 7 units, CRLF 2.
        assert!(doc.same_text(text));
        assert!(!doc.same_text("outro"));
    }

    #[test]
    fn many_mixed_texts_are_lossless() {
        let samples = [
            "Um assistente pode organizar ideias em uma lista. Para começar, escolha um objetivo e explique o contexto. Se receber uma resposta confusa, peça um exemplo. Antes de usar uma informação importante, confira a fonte.",
            "  Leading spaces.   Trailing spaces.   ",
            "Sem pontuação nenhuma aqui",
            "...",
            "?!",
            "a. b. c. D. E.",
            "\u{feff}BOM no início. Fim.",
            "Linha\n\n\n\nOutra linha\t\tcom tabs.",
            "x".repeat(501).as_str(),
        ]
        .map(String::from);
        for s in &samples {
            assert_lossless(s);
        }
    }

    #[test]
    fn thousands_uses_dots() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(1000), "1.000");
        assert_eq!(thousands(100_000), "100.000");
        assert_eq!(thousands(1_234_567), "1.234.567");
    }

    // ----- Player -----

    #[test]
    fn stopped_audio_cannot_advance_another_run() {
        let mut p = Player::new(3);
        let old = p.play();
        p.stop();
        let current = p.play();
        assert_ne!(old, current);
        p.ended(old);
        assert_eq!(p.index(), 0);
        p.ended(current);
        assert_eq!(p.index(), 1);
        p.ended(current);
        assert_eq!(p.index(), 1);
    }

    fn speaks(effects: &[Effect]) -> Vec<(u64, usize)> {
        effects
            .iter()
            .filter_map(|e| match e {
                Effect::Speak { generation, index } => Some((*generation, *index)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn empty_player_does_nothing() {
        let mut p = Player::new(0);
        assert_eq!(p.state(), State::Empty);
        p.play();
        p.next();
        p.repeat();
        p.pause();
        p.stop();
        assert!(p.drain().is_empty());
        assert_eq!(p.state(), State::Empty);
    }

    #[test]
    fn plays_through_to_the_end_one_sentence_at_a_time() {
        let mut p = Player::new(3);
        assert_eq!(p.state(), State::Ready);
        let g = p.play();
        assert_eq!(
            p.drain(),
            [Effect::Speak {
                generation: g,
                index: 0
            }]
        );
        assert_eq!(p.state(), State::Preparing);
        p.started(g);
        assert_eq!(p.state(), State::Playing);
        p.ended(g);
        let e = p.drain();
        assert_eq!(speaks(&e).len(), 1);
        let g2 = p.generation();
        assert_eq!(speaks(&e), [(g2, 1)]);
        p.started(g2);
        p.ended(g2);
        let g3 = p.generation();
        p.ended(g3);
        assert_eq!(p.state(), State::Done);
        assert_eq!(p.index(), 2);
        assert_eq!(p.drain().last(), Some(&Effect::Stop));
        // Ouvir after the end starts over at the first sentence.
        let g4 = p.play();
        assert_eq!(
            p.drain(),
            [Effect::Speak {
                generation: g4,
                index: 0
            }]
        );
    }

    #[test]
    fn pause_keeps_position_and_resume_does_not_duplicate() {
        let mut p = Player::new(5);
        let g = p.play();
        p.started(g);
        p.drain();
        for _ in 0..20 {
            p.toggle_pause();
            p.toggle_pause();
        }
        let e = p.drain();
        assert!(speaks(&e).is_empty(), "resume must not speak again");
        assert_eq!(e.iter().filter(|x| **x == Effect::Pause).count(), 20);
        assert_eq!(e.iter().filter(|x| **x == Effect::Resume).count(), 20);
        assert_eq!(p.state(), State::Playing);
        assert_eq!(p.index(), 0);
        assert_eq!(p.generation(), g);
    }

    #[test]
    fn pause_during_preparation_holds_the_audio() {
        let mut p = Player::new(2);
        let g = p.play();
        p.pause();
        assert_eq!(p.state(), State::Paused);
        // The synthesis finishes late; the worker holds it, the state stays.
        p.started(g);
        assert_eq!(p.state(), State::Paused);
        p.resume();
        assert_eq!(p.state(), State::Playing);
        let e = p.drain();
        assert_eq!(speaks(&e).len(), 1);
        assert_eq!(e.last(), Some(&Effect::Resume));
    }

    #[test]
    fn resume_before_audio_starts_goes_back_to_preparing() {
        let mut p = Player::new(2);
        p.play();
        p.pause();
        p.resume();
        assert_eq!(p.state(), State::Preparing);
    }

    #[test]
    fn repeat_and_next_use_new_generations() {
        let mut p = Player::new(3);
        let g = p.play();
        p.started(g);
        p.repeat();
        let r = p.generation();
        assert_ne!(r, g);
        assert_eq!(p.index(), 0);
        p.ended(g); // the replaced audio's end is stale
        assert_eq!(p.index(), 0);
        p.next();
        let n = p.generation();
        assert_eq!(p.index(), 1);
        p.ended(r);
        assert_eq!(p.index(), 1);
        p.next();
        assert_eq!(p.index(), 2);
        p.next(); // past the last: the reading ends
        assert_eq!(p.state(), State::Done);
        p.ended(n);
        assert_eq!(p.state(), State::Done);
        let all = p.drain();
        assert_eq!(speaks(&all).iter().map(|s| s.1).collect::<Vec<_>>(), [0, 0, 1, 2]);
    }

    #[test]
    fn repeat_while_paused_speaks_the_sentence() {
        let mut p = Player::new(3);
        let g = p.play();
        p.started(g);
        p.ended(g);
        p.pause();
        p.drain();
        p.repeat();
        assert_eq!(p.state(), State::Preparing);
        assert_eq!(speaks(&p.drain()), [(p.generation(), 1)]);
    }

    #[test]
    fn errors_after_stop_are_ignored_and_errors_keep_position() {
        let mut p = Player::new(3);
        let g = p.play();
        p.stop();
        p.failed(g, Failure::Device);
        assert_eq!(p.state(), State::Ready);
        let g = p.play();
        p.started(g);
        p.ended(g);
        let g2 = p.generation();
        p.failed(g2, Failure::Device);
        assert_eq!(p.state(), State::Error(Failure::Device));
        assert_eq!(p.index(), 1);
        p.drain();
        // A late end of the failed audio cannot move on.
        p.ended(g2);
        assert_eq!(p.index(), 1);
        // Ouvir retries the same sentence.
        let g3 = p.play();
        assert_eq!(
            p.drain(),
            [Effect::Speak {
                generation: g3,
                index: 1
            }]
        );
    }

    #[test]
    fn two_quick_voice_changes_leave_only_the_last_audio_valid() {
        let mut p = Player::new(4);
        let g = p.play();
        p.started(g);
        p.settings_changed();
        let a = p.generation();
        p.settings_changed();
        let b = p.generation();
        assert!(g < a && a < b);
        p.started(a);
        assert_eq!(p.state(), State::Preparing);
        p.ended(a);
        assert_eq!(p.index(), 0);
        p.started(b);
        assert_eq!(p.state(), State::Playing);
        let e = p.drain();
        assert_eq!(speaks(&e), [(g, 0), (a, 0), (b, 0)]);
    }

    #[test]
    fn settings_change_while_paused_speaks_again_on_resume() {
        let mut p = Player::new(2);
        let g = p.play();
        p.started(g);
        p.pause();
        p.drain();
        p.settings_changed();
        assert_eq!(p.drain(), [Effect::Stop]);
        assert_eq!(p.state(), State::Paused);
        p.ended(g);
        assert_eq!(p.index(), 0);
        p.resume();
        assert_eq!(speaks(&p.drain()), [(p.generation(), 0)]);
    }

    #[test]
    fn end_arriving_while_paused_holds_the_next_sentence() {
        let mut p = Player::new(3);
        let g = p.play();
        p.started(g);
        p.pause();
        p.ended(g);
        p.ended(g); // duplicated end
        assert_eq!(p.index(), 1);
        assert_eq!(p.state(), State::Paused);
        p.drain();
        p.resume();
        assert_eq!(speaks(&p.drain()), [(p.generation(), 1)]);
    }

    #[test]
    fn twenty_start_stop_cycles_never_speak_twice_at_once() {
        let mut p = Player::new(10);
        let mut stale = Vec::new();
        for _ in 0..20 {
            let g = p.play();
            stale.push(g);
            let e = p.drain();
            assert_eq!(speaks(&e).len(), 1);
            p.stop();
            assert_eq!(p.drain(), [Effect::Stop]);
        }
        for g in stale {
            p.started(g);
            p.ended(g);
            p.failed(g, Failure::Playback);
        }
        assert_eq!(p.state(), State::Ready);
        assert_eq!(p.index(), 0);
        assert!(p.drain().is_empty());
    }

    #[test]
    fn shutdown_with_audio_pending_stops_and_ignores_everything_after() {
        let mut p = Player::new(3);
        let g = p.play();
        p.shutdown();
        assert_eq!(
            p.drain(),
            [
                Effect::Speak {
                    generation: g,
                    index: 0
                },
                Effect::Stop
            ]
        );
        p.started(g);
        p.ended(g);
        p.play();
        assert_eq!(p.state(), State::Empty);
        assert!(p.drain().is_empty());
    }

    #[test]
    fn at_most_one_speak_per_command() {
        let mut p = Player::new(3);
        let cmds: [fn(&mut Player); 6] = [
            |p| _ = p.play(),
            Player::toggle_pause,
            Player::repeat,
            Player::next,
            Player::stop,
            Player::settings_changed,
        ];
        for round in 0..200usize {
            cmds[round * 7 % cmds.len()](&mut p);
            let e = p.drain();
            assert!(speaks(&e).len() <= 1, "round {round}: {e:?}");
            let g = p.generation();
            if round % 3 == 0 {
                p.started(g);
            }
            if round % 5 == 0 {
                p.ended(g);
            }
            let e = p.drain();
            assert!(speaks(&e).len() <= 1, "round {round}: {e:?}");
            assert!(p.index() < p.len());
        }
    }

    #[test]
    fn failure_codes_round_trip() {
        for f in [Failure::NoVoice, Failure::Synthesis, Failure::Device, Failure::Playback] {
            assert_eq!(Failure::from_code(f.code()), f);
            assert!(!f.message().is_empty());
        }
    }

    // ----- Voices and labels -----

    #[test]
    fn languages_prefer_brazilian_portuguese() {
        let langs = languages(["en-US", "pt-BR", "en-us", "es-MX"]);
        assert_eq!(langs.len(), 3);
        assert_eq!(langs[default_language(&langs, Some("en-US")).unwrap()], "pt-BR");
        let langs = languages(["en-GB", "en-US", "de-DE"]);
        assert_eq!(langs[default_language(&langs, Some("de-DE")).unwrap()], "de-DE");
        assert_eq!(langs[default_language(&langs, None).unwrap()], "en-US");
        assert_eq!(default_language(&[], None), None);
    }

    #[test]
    fn language_labels_are_readable_and_never_hide_a_tag() {
        assert_eq!(language_label("pt-BR"), "Português (Brasil) [pt-BR]");
        assert_eq!(language_label("en-us"), "Inglês (Estados Unidos) [en-us]");
        assert_eq!(language_label("xx-YY"), "xx-YY");
    }

    #[test]
    fn progress_label_is_one_based_with_a_text_state() {
        assert_eq!(progress_label(2, 24, State::Playing), "Frase 3 de 24 · Lendo");
        assert_eq!(progress_label(0, 0, State::Empty), "Nenhuma frase");
    }

    #[test]
    fn rates_cover_the_requested_speeds() {
        assert_eq!(RATES.map(|r| r.0), [0.75, 1.0, 1.25, 1.5]);
        assert_eq!(RATES[DEFAULT_RATE].0, 1.0);
    }
}
