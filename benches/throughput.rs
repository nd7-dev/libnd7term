//! Throughput benchmarks comparing `nd7term` against `vte` (parser-only) and
//! `alacritty_terminal` (parser + grid) on five deterministic 16 MiB VT streams.
//!
//! Uses the exact same corpus generators and PRNG seeds as `examples/gen_stream.rs`,
//! so `oracle/vtdriver --bench` measures `libghostty-vt` on identical inputs.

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
    let presets = ["ascii", "sgr", "cjk", "cursor", "source"];
    let mut group = c.benchmark_group("parser");
    group.sample_size(10);
    group.warm_up_time(Duration::from_secs(1));
    group.measurement_time(Duration::from_secs(3));
    group.throughput(Throughput::Bytes(STREAM_BYTES as u64));

    for preset in presets {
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
    let presets = ["ascii", "sgr", "cjk", "cursor", "source"];
    let sizes: &[(u16, u16, &str)] = &[(80, 24, "80x24"), (200, 50, "200x50")];

    for &(cols, rows, label) in sizes {
        let mut group = c.benchmark_group(format!("terminal_{label}"));
        group.sample_size(10);
        group.warm_up_time(Duration::from_secs(1));
        group.measurement_time(Duration::from_secs(3));
        group.throughput(Throughput::Bytes(STREAM_BYTES as u64));

        for preset in presets {
            let data = gen_corpus(preset, STREAM_BYTES);

            group.bench_with_input(BenchmarkId::new("nd7term", preset), &data, |b, bytes| {
                b.iter(|| {
                    let mut term = Nd7Terminal::new(Nd7Config::new(cols, rows));
                    term.feed(black_box(bytes));
                    black_box((term.cursor_x(), term.cursor_y(), term.scrollback_rows()))
                });
            });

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
