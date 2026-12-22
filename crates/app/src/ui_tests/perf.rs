//! Under `--features hotpath-alloc` the perf tests report through hotpath, whose guard each test
//! builds for its own report; the counting allocator lives at the crate root (main.rs). Without
//! the feature the guard does nothing and the tests are unchanged.

use std::time::{Duration, Instant};

use doc_model::{Document, Scope, Source};

use crate::model::DocModel;
use crate::ui_tests::Ui;

const PARA: &str = "Most of the friction in writing comes from choosing too early, and the other \
candidates quietly disappear before you can judge them in context with the real sentence.";

fn document(words: usize, groups: usize) -> String {
    let per = PARA.split_whitespace().count();
    let text = vec![PARA; words / per].join("\n\n") + "\n";
    let mut d = Document::from_text(&text);
    let stride = PARA.chars().count() + 2;
    for i in 0..groups {
        let at = i * stride + "Most of the ".len();
        let g = d.create_group(at..at + "friction".len(), Scope::Word).unwrap();
        for v in ["tension", "hesitation", "struggle"] {
            d.add_variant(g, v, Source::Me).unwrap();
        }
    }
    crate::format::serialize(&DocModel::new(d))
}

fn budget(ms: f64) -> Duration {
    let slack: f64 = std::env::var("PERF_SLACK").ok().and_then(|s| s.parse().ok()).unwrap_or(1.0);
    Duration::from_secs_f64(ms * slack / 1000.)
}

fn p99(mut samples: Vec<Duration>) -> Duration {
    samples.sort();
    let at = |q: usize| samples[(samples.len() * q / 100).min(samples.len() - 1)].as_secs_f64() * 1e3;
    eprintln!("perf:   p50 {:.2} p90 {:.2} p99 {:.2} max {:.2} ms (n={})", at(50), at(90), at(99), at(100), samples.len());
    samples[(samples.len() * 99 / 100).min(samples.len() - 1)]
}

fn check(what: &str, got: Duration, budget: Duration) {
    eprintln!("perf: {what}: {:.2} ms (budget {:.1} ms)", got.as_secs_f64() * 1e3, budget.as_secs_f64() * 1e3);
    assert!(got <= budget, "{what}: {got:?} is over the NFR-1 budget of {budget:?}");
}

/// ED-8
#[test]
#[ignore = "perf: run in release with scripts/perf_check.sh"]
fn nfr_1_keystroke_to_paint_at_20k_words() {
    let _hotpath = hotpath::HotpathGuardBuilder::new("perf").build();
    let mut ui = Ui::open(&document(20_000, 200));
    ui.with_app(crate::spell::Spelling::init);
    let mid = ui.text().chars().count() / 2;
    ui.caret_at(mid);
    let mut samples = Vec::new();
    for i in 0..320 {
        let t = Instant::now();
        ui.type_text(if i % 6 == 5 { " " } else { "x" });
        if i >= 20 {
            samples.push(t.elapsed());
        }
    }
    check("keystroke to paint, p99 at 20k words", p99(samples), budget(8.));
}

#[test]
#[ignore = "perf: run in release with scripts/perf_check.sh"]
fn nfr_1_cycling_at_20k_words() {
    let _hotpath = hotpath::HotpathGuardBuilder::new("perf").build();
    let mut ui = Ui::open(&document(20_000, 200));
    let g = ui.groups()[1].id;
    ui.hover_group(g);
    let mut samples = Vec::new();
    for i in 0..220 {
        let t = Instant::now();
        ui.keys("down");
        if i >= 20 {
            samples.push(t.elapsed());
        }
    }
    check("cycle to paint, p99 at 20k words", p99(samples), budget(8.));
}

#[test]
#[ignore = "perf: run in release with scripts/perf_check.sh"]
fn nfr_1_open_100k_words() {
    let _hotpath = hotpath::HotpathGuardBuilder::new("perf").build();
    let md = document(100_000, 300);
    // The first open in a process warms up font loading; time the second.
    let _ = Ui::open_timed(&md);
    let (ui, took) = Ui::open_timed(&md);
    assert!(ui.groups().len() >= 300);
    check("open 100k words to first frame", took, budget(300.));
}

/// PROJ-6
#[test]
#[ignore = "perf: run in release with scripts/perf_check.sh"]
fn nfr_1_keystroke_to_paint_beside_a_long_journal() {
    let _hotpath = hotpath::HotpathGuardBuilder::new("perf").build();
    let dir = crate::ui_tests::TempDir::new("perf-journal");
    let mut n = 0;
    for year in 2021..=2024 {
        for month in 1..=12 {
            for day in 1..=28 {
                if n < 1200 {
                    dir.file(&format!("{year}-{month:02}-{day:02}.md"), "Slept badly, the radiator ticking all night.\n");
                    n += 1;
                }
            }
        }
    }
    let mut ui = Ui::open_folder(&dir.0);
    assert!(ui.read(|ws, _| ws.panel_open()));
    ui.type_text("Today ");
    let mut samples = Vec::new();
    for i in 0..200 {
        let t = Instant::now();
        ui.type_text(if i % 2 == 0 { "a" } else { " " });
        samples.push(t.elapsed());
    }
    check("keystroke beside 1,200 entries p99", p99(samples), budget(8.));
}

/// PROJ-5
#[test]
#[ignore = "perf: run in release with scripts/perf_check.sh"]
fn nfr_1_flipping_between_chapters() {
    let _hotpath = hotpath::HotpathGuardBuilder::new("perf").build();
    let dir = crate::ui_tests::TempDir::new("perf-book");
    let chapter = document(8_000, 40);
    for i in 1..=10 {
        dir.file(&format!("{i:02}-chapter.md"), &chapter);
    }
    let mut ui = Ui::open_folder(&dir.0);
    ui.keys("cmd-p");
    let mut samples = Vec::new();
    for i in 0..40 {
        let t = Instant::now();
        ui.keys(if i % 20 < 9 { "down" } else if i % 20 == 9 || i % 20 == 19 { "cmd-p" } else { "up" });
        samples.push(t.elapsed());
    }
    check("flip between 8k-word chapters p99", p99(samples), budget(100.));
}

#[test]
#[ignore = "perf: run in release with scripts/perf_check.sh"]
fn nfr_1_keystroke_to_paint_beside_a_book() {
    let _hotpath = hotpath::HotpathGuardBuilder::new("perf").build();
    let dir = crate::ui_tests::TempDir::new("perf-beside");
    dir.file("01-chapter.md", &document(20_000, 200));
    for i in 2..=30 {
        dir.file(&format!("{i:02}-chapter.md"), "Short.\n");
    }
    let mut ui = Ui::open_folder(&dir.0);
    assert!(ui.read(|ws, _| ws.panel_open()));
    let mid = ui.text().chars().count() / 2;
    ui.caret_at(mid);
    let mut samples = Vec::new();
    for i in 0..220 {
        let t = Instant::now();
        ui.type_text(if i % 6 == 5 { " " } else { "x" });
        if i >= 20 {
            samples.push(t.elapsed());
        }
    }
    check("keystroke beside a 20k-word book p99", p99(samples), budget(8.));
}

/// dsky-ade6: every frame of the fade between writing's and editing's themes re-lays the visible
/// lines (their colours are in the line cache's key), so each must still fit a frame.
#[test]
#[ignore = "perf: run in release with scripts/perf_check.sh"]
fn nfr_1_mode_fade_frames_at_20k_words() {
    let _hotpath = hotpath::HotpathGuardBuilder::new("perf").build();
    let mut ui = Ui::open(&document(20_000, 200));
    ui.set_prefs(|p| {
        p.editing_theme = Some("manuscript".into());
        p.effects = crate::prefs::Effects::On;
    });
    let mut samples = Vec::new();
    for i in 0..12 {
        if i % 2 == 0 {
            ui.action(crate::actions::EditingMode);
        } else {
            ui.action(crate::actions::WritingMode);
        }
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(200) {
            let t = Instant::now();
            ui.draw();
            samples.push(t.elapsed());
        }
    }
    check("mode fade frame p99 at 20k words", p99(samples), budget(8.));
}

/// PROJ-6 at full size: a journal kept every day for `JOURNAL_YEARS` (default 2) years, ~450 words a
/// day with a date heading and a few tasks, as it would be after that long. Reports the scan, the
/// open with every row's counts, typing on today's page, flipping days, and finding across it.
#[test]
#[ignore = "perf: run in release with scripts/perf_check.sh"]
fn nfr_1_a_journal_kept_for_years() {
    use crate::project::{DateHeading, Kind, Settings};
    let years: i64 = std::env::var("JOURNAL_YEARS").ok().and_then(|s| s.parse().ok()).unwrap_or(2);
    let dir = crate::ui_tests::TempDir::new("perf-journal-years");
    crate::project::write_settings(
        &dir.0,
        &Settings { kind: Kind::Journal, notes: None, title: None, author: None, date: Some(DateHeading::Long), language: None, look: Default::default() },
    )
    .unwrap();
    const SENTENCES: [&str; 16] = [
        "Slept badly, the radiator ticking all night like someone tapping a pencil.",
        "In the morning the courtyard was white and nobody had walked across it yet.",
        "Wrote for two hours before breakfast and threw most of it away, which felt right.",
        "Masha called about the flat; the landlord still hasn't answered her letter.",
        "The chapter with the brother keeps getting longer and saying less.",
        "Walked to the river after lunch, the ice already grey at the edges.",
        "Read forty pages of the Turgenev and kept thinking about how little happens in it.",
        "Coffee with Pavel, who talked about money for an hour and then paid for both of us.",
        "I keep promising myself to answer letters on the day they come.",
        "A good idea on the tram: the letter should arrive after the funeral, not before.",
        "The neighbour's dog barked from six until the street lamps came on.",
        "Tired in the evening, but the scene at the station finally works.",
        "Bought bread, onions, a notebook with squared paper, and forgot the tea again.",
        "It rained all afternoon and I read in bed with the window open a little.",
        "Rewrote the opening paragraph four times and liked the second version best.",
        "Long talk with mother on the phone about the summer and who will stay where.",
    ];
    let today = chrono::Local::now().date_naive();
    let mut seed: u64 = 0x2545_f491_4f6c_dd1d;
    let mut rand = |n: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % n as u64) as usize
    };
    let (mut days, mut words) = (0usize, 0usize);
    for back in 1..=years * 365 {
        let d = today - chrono::Duration::days(back);
        let mut text = format!("# {}\n\n", d.format("%-d %B %Y"));
        for _ in 0..(4 + rand(5)) {
            let para: Vec<&str> = (0..(3 + rand(5))).map(|_| SENTENCES[rand(SENTENCES.len())]).collect();
            text += &para.join(" ");
            text += "\n\n";
        }
        if back % 3 == 0 {
            text += "- [ ] Answer the landlord\n- [x] Pay for the gas\n- [ ] Return the Turgenev\n";
        }
        words += english::word_count(&text);
        days += 1;
        dir.file(&d.format("%Y-%m-%d.md").to_string(), &text);
    }
    eprintln!("perf: journal of {days} days, {words} words");

    let t = Instant::now();
    let tree = crate::project::open(&dir.0);
    let scan = t.elapsed();
    assert_eq!(tree.in_order().count(), days);
    check("scan the journal's folder", scan, budget(300.));

    // The test executor runs the row counts (a background task in the app) before this returns.
    let t = Instant::now();
    let mut ui = Ui::open_folder(&dir.0);
    let opened = t.elapsed();
    assert!(ui.read(|ws, _| ws.panel_open()));
    let total = ui.element("project-open").label().unwrap_or_default().to_string();
    eprintln!("perf: open tasks in the foot: {total}");
    check("open the journal with every row counted", opened, budget(3000.));

    ui.type_text("Today ");
    let mut samples = Vec::new();
    for i in 0..220 {
        let t = Instant::now();
        ui.type_text(if i % 6 == 5 { " " } else { "x" });
        if i >= 20 {
            samples.push(t.elapsed());
        }
    }
    check("keystroke on today's page p99", p99(samples), budget(8.));

    let mut samples = Vec::new();
    for i in 0..40 {
        let t = Instant::now();
        ui.keys(if i < 20 { "cmd-[" } else { "cmd-]" });
        samples.push(t.elapsed());
    }
    check("flip to the day before or after p99", p99(samples), budget(100.));

    ui.keys("cmd-shift-f");
    // Each letter starts a search; time the one the last letter starts, alone.
    ui.type_text("landlor");
    let t = Instant::now();
    ui.type_text("d");
    let found = t.elapsed();
    let hits = ui.read(|ws, cx| ws.find.as_ref().map(|f| f.read(cx).files.len()).unwrap_or(0));
    eprintln!("perf: find in the journal: {hits} days with hits");
    check("find a word across the journal", found, budget(250.));
    let t = Instant::now();
    let files: Vec<_> = tree.in_order().map(|e| e.path.clone()).collect();
    for path in &files {
        let text = std::fs::read_to_string(path).unwrap();
        std::hint::black_box(crate::format::load(&text));
    }
    eprintln!("perf: of which reading and parsing every day: {:.1} ms", t.elapsed().as_secs_f64() * 1e3);
}
