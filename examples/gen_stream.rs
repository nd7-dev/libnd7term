//! Deterministic VT byte-stream generator for offline differential fuzzing
//! and benchmark corpora.
//!
//! Pure Rust with zero external dependencies (xorshift64 PRNG).
//!
//! Usage:
//!   gen_stream --seed 1 --len 1024
//!   gen_stream --bench-preset <ascii|sgr|cjk|cursor|source> --bytes 16777216

use std::env;
use std::io::{self, Write};
use std::process;

struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(if seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed
        })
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

fn gen_fuzz_stream(seed: u64, target_len: usize) -> Vec<u8> {
    const UTF8_SAMPLES: &[&str] = &[
        "é",
        "€",
        "α",
        "中",
        "日",
        "あ",
        "한",
        "🦀",
        "😀",
        "e\u{0301}",
        "\u{0308}",
    ];
    const SGR_PARAMS: &[&[u8]] = &[
        b"0",
        b"1",
        b"2",
        b"3",
        b"4",
        b"4:0",
        b"4:1",
        b"4:2",
        b"4:3",
        b"4:4",
        b"4:5",
        b"5",
        b"7",
        b"8",
        b"9",
        b"22",
        b"23",
        b"24",
        b"25",
        b"27",
        b"28",
        b"29",
        b"30",
        b"31",
        b"32",
        b"37",
        b"39",
        b"40",
        b"44",
        b"49",
        b"53",
        b"55",
        b"59",
        b"91",
        b"104",
        b"38;5;196",
        b"48;5;21",
        b"38;2;12;34;56",
        b"48:2::200:100:50",
        b"58;5;220",
        b"58:2::10:20:30",
    ];

    let mut rng = Rng::new(seed);
    let mut out = Vec::with_capacity(target_len + 64);

    while out.len() < target_len {
        let pick = rng.range(100);
        match pick {
            // Printable ASCII run
            0..=44 => {
                let run = 1 + rng.range(12);
                for _ in 0..run {
                    out.push(0x20 + rng.range(95) as u8);
                }
            }
            // Valid UTF-8 multibyte (narrow & wide)
            45..=57 => {
                let s = UTF8_SAMPLES[rng.range(UTF8_SAMPLES.len())];
                out.extend_from_slice(s.as_bytes());
            }
            // C0 controls (CR, LF, BS, HT, BEL, NUL)
            58..=67 => {
                const CTRLS: &[u8] = &[b'\r', b'\n', b'\x08', b'\t', b'\x07', 0x00];
                out.push(CTRLS[rng.range(CTRLS.len())]);
            }
            // SGR sequences
            68..=78 => {
                out.extend_from_slice(b"\x1b[");
                let n = 1 + rng.range(3);
                for i in 0..n {
                    if i > 0 {
                        out.push(b';');
                    }
                    out.extend_from_slice(SGR_PARAMS[rng.range(SGR_PARAMS.len())]);
                }
                out.push(b'm');
            }
            // Cursor motion, erase, scroll regions, T1 edit ops, and T2 modes/tabs/queries
            79..=91 => match rng.range(27) {
                0 => {
                    let r = rng.range(10);
                    let c = rng.range(25);
                    out.extend_from_slice(format!("\x1b[{r};{c}H").as_bytes());
                }
                1 => {
                    let n = rng.range(5);
                    out.extend_from_slice(format!("\x1b[{n}A").as_bytes());
                }
                2 => {
                    let n = rng.range(5);
                    out.extend_from_slice(format!("\x1b[{n}B").as_bytes());
                }
                3 => {
                    let n = rng.range(8);
                    out.extend_from_slice(format!("\x1b[{n}C").as_bytes());
                }
                4 => {
                    let n = rng.range(8);
                    out.extend_from_slice(format!("\x1b[{n}D").as_bytes());
                }
                5 => {
                    let n = rng.range(4);
                    out.extend_from_slice(format!("\x1b[{n}E").as_bytes());
                }
                6 => {
                    let n = rng.range(4);
                    out.extend_from_slice(format!("\x1b[{n}F").as_bytes());
                }
                7 => {
                    let c = rng.range(25);
                    out.extend_from_slice(format!("\x1b[{c}G").as_bytes());
                }
                8 => {
                    let r = rng.range(10);
                    out.extend_from_slice(format!("\x1b[{r}d").as_bytes());
                }
                9 => {
                    let mode = rng.range(4);
                    out.extend_from_slice(format!("\x1b[{mode}J").as_bytes());
                }
                10 => {
                    let mode = rng.range(3);
                    out.extend_from_slice(format!("\x1b[{mode}K").as_bytes());
                }
                11 => {
                    // DECSTBM
                    let t = rng.range(5);
                    let b = rng.range(8);
                    out.extend_from_slice(format!("\x1b[{t};{b}r").as_bytes());
                }
                12 => {
                    // ICH
                    let n = rng.range(6);
                    out.extend_from_slice(format!("\x1b[{n}@").as_bytes());
                }
                13 => {
                    // DCH
                    let n = rng.range(6);
                    out.extend_from_slice(format!("\x1b[{n}P").as_bytes());
                }
                14 => {
                    // IL
                    let n = rng.range(5);
                    out.extend_from_slice(format!("\x1b[{n}L").as_bytes());
                }
                15 => {
                    // DL
                    let n = rng.range(5);
                    out.extend_from_slice(format!("\x1b[{n}M").as_bytes());
                }
                16 => {
                    // ECH
                    let n = rng.range(8);
                    out.extend_from_slice(format!("\x1b[{n}X").as_bytes());
                }
                17 => {
                    // SU / SD
                    let n = rng.range(4);
                    let fin = if rng.range(2) == 0 { 'S' } else { 'T' };
                    out.extend_from_slice(format!("\x1b[{n}{fin}").as_bytes());
                }
                18 => {
                    // REP
                    let n = 1 + rng.range(5);
                    out.extend_from_slice(format!("\x1b[{n}b").as_bytes());
                }
                19 => {
                    // DECLRMM + DECSLRM
                    if rng.range(3) == 0 {
                        out.extend_from_slice(b"\x1b[?69l");
                    } else {
                        let l = 1 + rng.range(8);
                        let r = l + 2 + rng.range(10);
                        out.extend_from_slice(format!("\x1b[?69h\x1b[{l};{r}s").as_bytes());
                    }
                }
                20 => {
                    // DECIC / DECDC
                    let n = rng.range(4);
                    let fin = if rng.range(2) == 0 { '}' } else { '~' };
                    out.extend_from_slice(format!("\x1b[{n}'{fin}").as_bytes());
                }
                21 => {
                    // DECSCA + DECSED / DECSEL
                    const SEQS: &[&[u8]] = &[
                        b"\x1b[1\"q",
                        b"\x1b[2\"q",
                        b"\x1b[?0K",
                        b"\x1b[?2K",
                        b"\x1b[?0J",
                    ];
                    out.extend_from_slice(SEQS[rng.range(SEQS.len())]);
                }
                22 => {
                    // IRM / DECOM / DECSTR / DECTCEM / reverse wrap / LNM
                    const MODES: &[&[u8]] = &[
                        b"\x1b[4h",
                        b"\x1b[4l",
                        b"\x1b[20h",
                        b"\x1b[20l",
                        b"\x1b[?6h",
                        b"\x1b[?6l",
                        b"\x1b[?25h",
                        b"\x1b[?25l",
                        b"\x1b[?45h",
                        b"\x1b[?45l",
                        b"\x1b[?1045h",
                        b"\x1b[?1045l",
                        b"\x1b[!p",
                    ];
                    out.extend_from_slice(MODES[rng.range(MODES.len())]);
                }
                23 => {
                    // Alt screen modes 47 / 1047 / 1049 + XTSAVE / XTRESTORE
                    const ALT: &[&[u8]] = &[
                        b"\x1b[?47h",
                        b"\x1b[?47l",
                        b"\x1b[?1047h",
                        b"\x1b[?1047l",
                        b"\x1b[?1049h",
                        b"\x1b[?1049l",
                        b"\x1b[?7s",
                        b"\x1b[?7r",
                        b"\x1b[?25s",
                        b"\x1b[?25r",
                    ];
                    out.extend_from_slice(ALT[rng.range(ALT.len())]);
                }
                24 => {
                    // Tabstops (TBC / CHT / CBT) + Kitty keyboard stack
                    const TABS_KITTY: &[&[u8]] = &[
                        b"\x1b[0g",
                        b"\x1b[3g",
                        b"\x1b[1I",
                        b"\x1b[2Z",
                        b"\x1b[>1u",
                        b"\x1b[>5u",
                        b"\x1b[<1u",
                        b"\x1b[=3;2u",
                        b"\x1b[=1;3u",
                        b"\x1b[?u",
                    ];
                    out.extend_from_slice(TABS_KITTY[rng.range(TABS_KITTY.len())]);
                }
                25 => {
                    // Queries: DA1/2/3, DSR 5/6/?6, DECRQM, XTVERSION
                    const QUERIES: &[&[u8]] = &[
                        b"\x1b[c",
                        b"\x1b[>c",
                        b"\x1b[=c",
                        b"\x1b[5n",
                        b"\x1b[6n",
                        b"\x1b[?6n",
                        b"\x1b[?7$p",
                        b"\x1b[4$p",
                        b"\x1b[?117$p",
                        b"\x1b[?9999$p",
                        b"\x1b[>q",
                    ];
                    out.extend_from_slice(QUERIES[rng.range(QUERIES.len())]);
                }
                _ => {
                    // SCOSC / SCORC
                    if rng.range(2) == 0 {
                        out.extend_from_slice(b"\x1b[s");
                    } else {
                        out.extend_from_slice(b"\x1b[u");
                    }
                }
            },
            // ESC IND / NEL / RI / DECSC / DECRC / DECBI / DECFI / DECALN / HTS / charsets
            92..=95 => {
                const ESCS: &[&[u8]] = &[
                    b"\x1bD", b"\x1bE", b"\x1bM", b"\x1b7", b"\x1b8", b"\x1b6", b"\x1b9",
                    b"\x1b#8", b"\x1bH", b"\x1b(0", b"\x1b(A", b"\x1b(B", b"\x1b)0", b"\x1b*0",
                    b"\x1bN", b"\x0e", b"\x0f",
                ];
                out.extend_from_slice(ESCS[rng.range(ESCS.len())]);
            }
            // OSC (title / hyperlink)
            96..=97 => {
                const OSCS: &[&[u8]] = &[
                    b"\x1b]0;fuzz-title\x07",
                    b"\x1b]2;st-title\x1b\\",
                    b"\x1b]8;;https://example.com\x1b\\",
                    b"\x1b]8;;\x1b\\",
                ];
                out.extend_from_slice(OSCS[rng.range(OSCS.len())]);
            }
            // Invalid UTF-8 & malformed / aborted CSI
            _ => match rng.range(4) {
                0 => out.extend_from_slice(&[0x80, 0xFF]),
                1 => out.extend_from_slice(&[0xE4, 0xB8]),
                2 => out.extend_from_slice(b"\x1b[:31m"),
                _ => out.extend_from_slice(b"\x1b[31\x18"),
            },
        }
    }

    out.truncate(target_len);
    out
}

/// Deterministic benchmark corpora matching `benches/throughput.rs`.
fn gen_bench_preset(preset: &str, target_bytes: usize) -> Option<Vec<u8>> {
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
        _ => return None,
    }
    out.truncate(target_bytes);
    Some(out)
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let mut seed: u64 = 1;
    let mut len: usize = 1024;
    let mut preset: Option<String> = None;
    let mut bytes: usize = 16 * 1024 * 1024;

    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--seed" if i + 1 < args.len() => {
                seed = args[i + 1].parse().unwrap_or(1);
                i += 2;
            }
            "--len" if i + 1 < args.len() => {
                len = args[i + 1].parse().unwrap_or(1024);
                i += 2;
            }
            "--bench-preset" if i + 1 < args.len() => {
                preset = Some(args[i + 1].clone());
                i += 2;
            }
            "--bytes" if i + 1 < args.len() => {
                bytes = args[i + 1].parse().unwrap_or(16 * 1024 * 1024);
                i += 2;
            }
            other => {
                eprintln!("unknown argument: {other}");
                process::exit(2);
            }
        }
    }

    let data = if let Some(p) = preset {
        match gen_bench_preset(&p, bytes) {
            Some(d) => d,
            None => {
                eprintln!("unknown preset: {p} (expected ascii|sgr|cjk|cursor|source)");
                process::exit(2);
            }
        }
    } else {
        gen_fuzz_stream(seed, len)
    };

    let mut stdout = io::stdout().lock();
    if let Err(e) = stdout.write_all(&data) {
        eprintln!("write error: {e}");
        process::exit(1);
    }
}
