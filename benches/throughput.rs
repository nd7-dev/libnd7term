//! Throughput benchmarks comparing `nd7term` against `vte` (parser-only) and
//! `alacritty_terminal` (parser + grid) on eight deterministic 16 MiB VT streams.
//!
//! The `ascii`, `sgr`, `cjk`, `cursor` and `source` streams use the same corpus
//! generators and PRNG seeds as `examples/gen_stream.rs`, so `oracle/vtdriver
//! --bench` measures `libghostty-vt` on identical inputs. The `arabic`,
//! `arabic-harakat` and `mixed` streams carry the script-heavy text that the
//! renderer benchmark in nd7-core feeds, so the two suites can be read together.

use std::hint::black_box;
use std::time::Duration;

use alacritty_terminal::event::VoidListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::{Config as AlacConfig, Term as AlacTerm};
use alacritty_terminal::vte::ansi::Processor as AlacProcessor;
use criterion::{BenchmarkId, Criterion, Throughput, criterion_group, criterion_main};

use nd7term::grid::{Config as Nd7Config, Terminal as Nd7Terminal};
use nd7term::stream::{Handler as Nd7Handler, Stream as Nd7Stream};

const STREAM_BYTES: usize = 16 * 1024 * 1024;

const PRESETS: [&str; 8] = [
    "ascii",
    "sgr",
    "cjk",
    "cursor",
    "source",
    "arabic",
    "arabic-harakat",
    "mixed",
];

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    #[inline]
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    #[inline]
    fn range(&mut self, upper: usize) -> usize {
        (self.next_u64() as usize) % upper
    }
}

/// Arabic fragments with the number of grid cells each occupies. Harakat join
/// their base cell under mode 2027; the lam-alef pair stays two cells.
const ARABIC_HARAKAT: &[(&str, u16)] = &[
    ("مَرْحَبًا", 5),
    (" ", 1),
    ("بِالْعَالَم", 7),
    (" ", 1),
    ("لا", 2),
    (" ", 1),
    ("كِتَاب", 4),
    (" ", 1),
    ("٠١٢٣٤٥٦٧٨٩", 10),
    (" ", 1),
    ("بَرْمَجَة", 5),
    (" ", 1),
    ("طَرَفِيَّة", 5),
    (" ", 1),
    ("0123456789", 10),
    (" ", 1),
    ("اللُّغَة", 5),
    (" ", 1),
    ("سَلَام", 4),
    (" ", 1),
];

/// The same words without harakat. The marks are zero-width, so every fragment
/// keeps the width it has in `ARABIC_HARAKAT`.
const ARABIC: &[(&str, u16)] = &[
    ("مرحبا", 5),
    (" ", 1),
    ("بالعالم", 7),
    (" ", 1),
    ("لا", 2),
    (" ", 1),
    ("كتاب", 4),
    (" ", 1),
    ("٠١٢٣٤٥٦٧٨٩", 10),
    (" ", 1),
    ("برمجة", 5),
    (" ", 1),
    ("طرفية", 5),
    (" ", 1),
    ("0123456789", 10),
    (" ", 1),
    ("اللغة", 5),
    (" ", 1),
    ("سلام", 4),
    (" ", 1),
];

/// Mixed-script fragments with the number of grid cells each occupies: East
/// Asian wide characters and emoji sequences take two, SGR escapes take none.
const MIXED: &[(&str, u16)] = &[
    ("\x1b[38;5;203m", 0),
    ("ls", 2),
    (" -la ", 5),
    ("مَرْحَبًا", 5),
    (" ", 1),
    ("\x1b[1;38;5;75m", 0),
    ("שָׁלוֹם", 4),
    (" ", 1),
    ("日本語", 6),
    (" ", 1),
    ("\x1b[0m", 0),
    ("👩‍💻", 2),
    ("👍🏽", 2),
    ("🇸🇦", 2),
    (" ", 1),
    ("\x1b[38;2;120;200;160m", 0),
    ("cafe\u{301}", 4),
    (" ", 1),
    ("テスト", 6),
    (" ", 1),
    ("→", 1),
    ("42", 2),
    (" ", 1),
    ("\x1b[0m", 0),
];

/// Fill `cols` cells from `fragments`, starting at `tick` so consecutive calls
/// shift the text. Cells a fragment cannot fill are padded with ASCII that
/// varies with `tick`, so every cell of the row changes between frames.
fn fill_cells(fragments: &[(&str, u16)], cols: u16, tick: usize, out: &mut Vec<u8>) {
    let mut filled = 0u16;
    let mut i = tick;
    while filled < cols {
        let (text, width) = fragments[i % fragments.len()];
        if filled + width <= cols {
            out.extend_from_slice(text.as_bytes());
            filled += width;
        } else {
            out.push(b'!' + ((i + tick) % 90) as u8);
            filled += 1;
        }
        i += 1;
    }
}

fn gen_corpus(preset: &str, target_bytes: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(target_bytes + 256);
    match preset {
        "ascii" => {
            let line =
                b"The quick brown fox jumps over the lazy dog 0123456789 !@#$%^&*()_+-=[]{}\r\n";
            while out.len() < target_bytes {
                out.extend_from_slice(line);
            }
        }
        "sgr" => {
            let mut rng = Rng::new(0x5347_525F_0001);
            let mut col = 0usize;
            while out.len() < target_bytes {
                let fg = 30 + rng.range(8);
                let bg = 40 + rng.range(8);
                let bold = rng.range(2);
                out.extend_from_slice(format!("\x1b[{bold};{fg};{bg}m").as_bytes());
                let ch = b'a' + rng.range(26) as u8;
                out.push(ch);
                col += 1;
                if col == 72 {
                    out.extend_from_slice(b"\x1b[0m\r\n");
                    col = 0;
                }
            }
        }
        "cjk" => {
            let line = "日本語テキスト処理と絵文字🦀😀🚀のベンチマーク行です。\r\n".as_bytes();
            while out.len() < target_bytes {
                out.extend_from_slice(line);
            }
        }
        "cursor" => {
            let mut rng = Rng::new(0x4355_5253_0002);
            while out.len() < target_bytes {
                let r = 1 + rng.range(24);
                let c = 1 + rng.range(70);
                let fg = 31 + rng.range(7);
                out.extend_from_slice(format!("\x1b[{r};{c}H\x1b[{fg}mFRAME_CELL").as_bytes());
            }
        }
        "source" => {
            let chunk = concat!(
                "\x1b[34mfn\x1b[0m \x1b[32mprocess_chunk\x1b[0m(buf: &[\x1b[33mu8\x1b[0m]) -> \x1b[33musize\x1b[0m {\r\n",
                "    \x1b[34mlet\x1b[0m \x1b[34mmut\x1b[0m count = \x1b[35m0\x1b[0m;\r\n",
                "    \x1b[34mfor\x1b[0m &b \x1b[34min\x1b[0m buf {\r\n",
                "        \x1b[34mif\x1b[0m b >= \x1b[35m0x20\x1b[0m && b < \x1b[35m0x7F\x1b[0m {\r\n",
                "            count += \x1b[35m1\x1b[0m;\r\n",
                "        }\r\n",
                "    }\r\n",
                "    count\r\n",
                "}\r\n",
            )
            .as_bytes();
            while out.len() < target_bytes {
                out.extend_from_slice(chunk);
            }
        }
        "arabic" | "arabic-harakat" | "mixed" => {
            let fragments = match preset {
                "arabic" => ARABIC,
                "arabic-harakat" => ARABIC_HARAKAT,
                _ => MIXED,
            };
            let mut tick = 0usize;
            while out.len() < target_bytes {
                fill_cells(fragments, 72, tick, &mut out);
                out.extend_from_slice(b"\x1b[0m\r\n");
                tick += 1;
            }
        }
        _ => unreachable!("unknown preset"),
    }
    out.truncate(target_bytes);
    out
}

#[derive(Default)]
struct NoopNd7(usize);

impl Nd7Handler for NoopNd7 {
    #[inline]
    fn print_ascii(&mut self, bytes: &[u8]) {
        self.0 = self.0.wrapping_add(bytes.len());
    }
    #[inline]
    fn print(&mut self, ch: char) {
        self.0 = self.0.wrapping_add(ch as usize);
    }
    #[inline]
    fn execute(&mut self, byte: u8) {
        self.0 = self.0.wrapping_add(byte as usize);
    }
    #[inline]
    fn csi_dispatch(&mut self, csi: nd7term::parser::Csi<'_>) {
        self.0 = self.0.wrapping_add(csi.final_byte as usize);
    }
    #[inline]
    fn esc_dispatch(&mut self, esc: nd7term::parser::Esc<'_>) {
        self.0 = self.0.wrapping_add(esc.final_byte as usize);
    }
}

#[derive(Default)]
struct NoopVte(usize);

impl vte::Perform for NoopVte {
    #[inline]
    fn print(&mut self, c: char) {
        self.0 = self.0.wrapping_add(c as usize);
    }
    #[inline]
    fn execute(&mut self, byte: u8) {
        self.0 = self.0.wrapping_add(byte as usize);
    }
    #[inline]
    fn csi_dispatch(
        &mut self,
        _params: &vte::Params,
        _intermediates: &[u8],
        _ignore: bool,
        action: char,
    ) {
        self.0 = self.0.wrapping_add(action as usize);
    }
    #[inline]
    fn esc_dispatch(&mut self, _intermediates: &[u8], _ignore: bool, byte: u8) {
        self.0 = self.0.wrapping_add(byte as usize);
    }
}

#[derive(Clone, Copy)]
struct TermDims {
    cols: usize,
    rows: usize,
}

impl Dimensions for TermDims {
    fn total_lines(&self) -> usize {
        self.rows
    }
    fn screen_lines(&self) -> usize {
        self.rows
    }
    fn columns(&self) -> usize {
        self.cols
    }
}

fn bench_parser(c: &mut Criterion) {
    let mut group = c.benchmark_group("parser");
    group.sample_size(10);
    group.warm_up_time(Duration::from_secs(1));
    group.measurement_time(Duration::from_secs(3));
    group.throughput(Throughput::Bytes(STREAM_BYTES as u64));

    for preset in PRESETS {
        let data = gen_corpus(preset, STREAM_BYTES);

        group.bench_with_input(BenchmarkId::new("nd7term", preset), &data, |b, bytes| {
            b.iter(|| {
                let mut stream = Nd7Stream::new();
                let mut sink = NoopNd7::default();
                stream.feed(black_box(bytes), &mut sink);
                black_box(sink.0)
            });
        });

        group.bench_with_input(BenchmarkId::new("vte", preset), &data, |b, bytes| {
            b.iter(|| {
                let mut parser = vte::Parser::new();
                let mut sink = NoopVte::default();
                parser.advance(&mut sink, black_box(bytes));
                black_box(sink.0)
            });
        });
    }
    group.finish();
}

fn bench_terminal(c: &mut Criterion) {
    let sizes: &[(u16, u16, &str)] = &[(80, 24, "80x24"), (200, 50, "200x50")];

    for &(cols, rows, label) in sizes {
        let mut group = c.benchmark_group(format!("terminal_{label}"));
        group.sample_size(10);
        group.warm_up_time(Duration::from_secs(1));
        group.measurement_time(Duration::from_secs(3));
        group.throughput(Throughput::Bytes(STREAM_BYTES as u64));

        for preset in PRESETS {
            let data = gen_corpus(preset, STREAM_BYTES);

            group.bench_with_input(BenchmarkId::new("nd7term", preset), &data, |b, bytes| {
                b.iter(|| {
                    let mut term = Nd7Terminal::new(Nd7Config::new(cols, rows));
                    term.feed(black_box(bytes));
                    black_box((term.cursor_x(), term.cursor_y(), term.scrollback_rows()))
                });
            });

            group.bench_with_input(
                BenchmarkId::new("nd7term-2027", preset),
                &data,
                |b, bytes| {
                    b.iter(|| {
                        let mut term = Nd7Terminal::new(Nd7Config::new(cols, rows));
                        term.feed(b"\x1b[?2027h");
                        term.feed(black_box(bytes));
                        black_box((term.cursor_x(), term.cursor_y(), term.scrollback_rows()))
                    });
                },
            );

            let dims = TermDims {
                cols: usize::from(cols),
                rows: usize::from(rows),
            };
            group.bench_with_input(
                BenchmarkId::new("alacritty_terminal", preset),
                &data,
                |b, bytes| {
                    b.iter(|| {
                        let mut term = AlacTerm::new(AlacConfig::default(), &dims, VoidListener);
                        let mut proc =
                            AlacProcessor::<alacritty_terminal::vte::ansi::StdSyncHandler>::new();
                        proc.advance(&mut term, black_box(bytes));
                        black_box(term.grid().cursor.point)
                    });
                },
            );
        }
        group.finish();
    }
}

criterion_group!(benches, bench_parser, bench_terminal);
criterion_main!(benches);
