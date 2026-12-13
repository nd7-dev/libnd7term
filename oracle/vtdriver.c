/*
 * Offline ABI differential driver & throughput bench harness.
 *
 * Written solely against `<ghostty/vt.h>` so the exact same C source compiles
 * and links against either `libghostty-vt` (offline oracle) or `nd7term-vt-abi`.
 */

#include <ghostty/vt.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

static uint8_t *read_all_stdin(size_t *out_len) {
    size_t cap = 65536;
    size_t len = 0;
    uint8_t *buf = malloc(cap);
    if (!buf) return NULL;
    for (;;) {
        if (len == cap) {
            cap *= 2;
            uint8_t *next = realloc(buf, cap);
            if (!next) {
                free(buf);
                return NULL;
            }
            buf = next;
        }
        size_t n = fread(buf + len, 1, cap - len, stdin);
        len += n;
        if (n == 0) break;
    }
    *out_len = len;
    return buf;
}

static uint8_t *read_file(const char *path, size_t *out_len) {
    FILE *f = fopen(path, "rb");
    if (!f) return NULL;
    if (fseek(f, 0, SEEK_END) != 0) {
        fclose(f);
        return NULL;
    }
    long sz = ftell(f);
    if (sz < 0) {
        fclose(f);
        return NULL;
    }
    rewind(f);
    uint8_t *buf = malloc((size_t)sz + 1);
    if (!buf) {
        fclose(f);
        return NULL;
    }
    size_t n = fread(buf, 1, (size_t)sz, f);
    fclose(f);
    *out_len = n;
    return buf;
}

static void print_color(GhosttyStyleColor c) {
    switch (c.tag) {
        case GHOSTTY_STYLE_COLOR_NONE:
            printf("-");
            break;
        case GHOSTTY_STYLE_COLOR_PALETTE:
            printf("p%u", (unsigned)c.value.palette);
            break;
        case GHOSTTY_STYLE_COLOR_RGB:
            printf("#%02x%02x%02x",
                   (unsigned)c.value.rgb.r,
                   (unsigned)c.value.rgb.g,
                   (unsigned)c.value.rgb.b);
            break;
        default:
            printf("?%u", (unsigned)c.tag);
            break;
    }
}

typedef struct {
    uint8_t *data;
    size_t len;
    size_t cap;
} PtyBuf;

static void on_write_pty(GhosttyTerminal term, void *ud, const uint8_t *data, size_t len) {
    (void)term;
    PtyBuf *b = (PtyBuf *)ud;
    if (!b || !data || len == 0) return;
    if (b->len + len > b->cap) {
        size_t ncap = b->cap ? b->cap * 2 : 1024;
        while (ncap < b->len + len) ncap *= 2;
        uint8_t *next = realloc(b->data, ncap);
        if (!next) return;
        b->data = next;
        b->cap = ncap;
    }
    memcpy(b->data + b->len, data, len);
    b->len += len;
}

static void print_escaped_pty(const uint8_t *data, size_t len) {
    for (size_t i = 0; i < len; i++) {
        uint8_t c = data[i];
        if (c == 0x1B) {
            printf("\\x1b");
        } else if (c >= 0x20 && c <= 0x7E && c != '\\') {
            putchar((int)c);
        } else {
            printf("\\x%02x", (unsigned)c);
        }
    }
    putchar('\n');
}

static double now_secs(void) {
    struct timespec ts;
    clock_gettime(CLOCK_MONOTONIC, &ts);
    return (double)ts.tv_sec + (double)ts.tv_nsec * 1e-9;
}

int main(int argc, char **argv) {
    uint16_t cols = 80;
    uint16_t rows = 24;
    bool dump_styles = true;
    bool dump_full = false;
    int bench_iters = 0;
    int bench_ops_iters = 0;
    const char *input_path = NULL;
    uint16_t resize_cols[16];
    uint16_t resize_rows[16];
    int num_resizes = 0;
    const char *scroll_spec = NULL;

    for (int i = 1; i < argc; i++) {
        if (strcmp(argv[i], "--cols") == 0 && i + 1 < argc) {
            cols = (uint16_t)atoi(argv[++i]);
        } else if (strcmp(argv[i], "--rows") == 0 && i + 1 < argc) {
            rows = (uint16_t)atoi(argv[++i]);
        } else if (strcmp(argv[i], "--resize") == 0 && i + 1 < argc && num_resizes < 16) {
            unsigned rc = 0, rr = 0;
            if (sscanf(argv[++i], "%ux%u", &rc, &rr) == 2) {
                resize_cols[num_resizes] = (uint16_t)rc;
                resize_rows[num_resizes] = (uint16_t)rr;
                num_resizes++;
            }
        } else if (strcmp(argv[i], "--scroll") == 0 && i + 1 < argc) {
            scroll_spec = argv[++i];
        } else if (strcmp(argv[i], "--no-styles") == 0) {
            dump_styles = false;
        } else if (strcmp(argv[i], "--full") == 0) {
            dump_full = true;
        } else if (strcmp(argv[i], "--bench") == 0 && i + 1 < argc) {
            bench_iters = atoi(argv[++i]);
        } else if (strcmp(argv[i], "--bench-ops") == 0 && i + 1 < argc) {
            bench_ops_iters = atoi(argv[++i]);
        } else if (strcmp(argv[i], "--input") == 0 && i + 1 < argc) {
            input_path = argv[++i];
        } else {
            fprintf(stderr, "usage: %s [--cols N] [--rows N] [--resize CxR] [--scroll SPEC] [--no-styles] [--bench ITERS] [--input FILE]\n", argv[0]);
            return 2;
        }
    }

    size_t len = 0;
    uint8_t *input = input_path ? read_file(input_path, &len) : read_all_stdin(&len);
    if (!input) {
        fprintf(stderr, "error: failed to read input\n");
        return 1;
    }

    if (bench_iters > 0) {
        double best = 1e9;
        double total = 0.0;
        for (int it = 0; it < bench_iters; it++) {
            GhosttyTerminal term = NULL;
            if (ghostty_terminal_new(NULL, &term, cols, rows) != GHOSTTY_SUCCESS) {
                fprintf(stderr, "error: ghostty_terminal_new failed\n");
                free(input);
                return 1;
            }
            double t0 = now_secs();
            ghostty_terminal_vt_write(term, input, len);
            double dt = now_secs() - t0;
            if (dt < best) best = dt;
            total += dt;
            ghostty_terminal_free(term);
        }
        double mean = total / (double)bench_iters;
        double mib = (double)len / (1024.0 * 1024.0);
        printf("bytes=%zu iters=%d best_s=%.6f mean_s=%.6f best_mib_s=%.2f mean_mib_s=%.2f\n",
               len, bench_iters, best, mean, mib / best, mib / mean);
        free(input);
        return 0;
    }

    if (bench_ops_iters > 0) {
        GhosttyTerminal term = NULL;
        if (ghostty_terminal_new(NULL, &term, cols, rows) != GHOSTTY_SUCCESS) {
            fprintf(stderr, "error: ghostty_terminal_new failed\n");
            free(input);
            return 1;
        }
        ghostty_terminal_vt_write(term, input, len);

        /* 1. RenderState steady-state (clean) & 1-line dirty update */
        GhosttyRenderState rs = NULL;
        ghostty_render_state_new(NULL, &rs);
        ghostty_render_state_update(rs, term);
        GhosttyRenderStateDirty clean = GHOSTTY_RENDER_STATE_DIRTY_FALSE;
        ghostty_render_state_set(rs, GHOSTTY_RENDER_STATE_OPT_DIRTY, &clean);

        int r_iters = bench_ops_iters * 200;
        double t0 = now_secs();
        for (int i = 0; i < r_iters; i++) {
            ghostty_render_state_update(rs, term);
            ghostty_render_state_set(rs, GHOSTTY_RENDER_STATE_OPT_DIRTY, &clean);
        }
        double render_clean_us = (now_secs() - t0) * 1e6 / (double)r_iters;

        const uint8_t tick_line[] = "\x1b[1;1HFrame 00001 \x1b[32mOK\x1b[0m";
        t0 = now_secs();
        for (int i = 0; i < r_iters; i++) {
            ghostty_terminal_vt_write(term, tick_line, sizeof(tick_line) - 1);
            ghostty_render_state_update(rs, term);
            ghostty_render_state_set(rs, GHOSTTY_RENDER_STATE_OPT_DIRTY, &clean);
        }
        double render_dirty_us = (now_secs() - t0) * 1e6 / (double)r_iters;
        ghostty_render_state_free(rs);

        /* 2. Formatter PLAIN and VT */
        GhosttyFormatterFormat emit_plain = GHOSTTY_FORMATTER_FORMAT_PLAIN;
        GhosttyFormatterFormat emit_vt = GHOSTTY_FORMATTER_FORMAT_VT;
        bool fmt_trim = true;

        double fmt_plain_best = 1e9;
        for (int i = 0; i < bench_ops_iters; i++) {
            GhosttyFormatter fmt = NULL;
            uint8_t *buf = NULL;
            size_t out_len = 0;
            t0 = now_secs();
            ghostty_formatter_terminal_new(NULL, &fmt, term);
            ghostty_formatter_set(fmt, GHOSTTY_FORMATTER_OPT_EMIT, &emit_plain);
            ghostty_formatter_set(fmt, GHOSTTY_FORMATTER_OPT_TRIM, &fmt_trim);
            ghostty_formatter_format_alloc(fmt, NULL, &buf, &out_len);
            double dt = now_secs() - t0;
            if (dt < fmt_plain_best) fmt_plain_best = dt;
            ghostty_free(NULL, buf, out_len);
            ghostty_formatter_free(fmt);
        }

        double fmt_vt_best = 1e9;
        for (int i = 0; i < bench_ops_iters; i++) {
            GhosttyFormatter fmt = NULL;
            uint8_t *buf = NULL;
            size_t out_len = 0;
            t0 = now_secs();
            ghostty_formatter_terminal_new(NULL, &fmt, term);
            ghostty_formatter_set(fmt, GHOSTTY_FORMATTER_OPT_EMIT, &emit_vt);
            ghostty_formatter_set(fmt, GHOSTTY_FORMATTER_OPT_TRIM, &fmt_trim);
            ghostty_formatter_format_alloc(fmt, NULL, &buf, &out_len);
            double dt = now_secs() - t0;
            if (dt < fmt_vt_best) fmt_vt_best = dt;
            ghostty_free(NULL, buf, out_len);
            ghostty_formatter_free(fmt);
        }

        /* 3. Search full history */
        double search_best = 1e9;
        GhosttyString needle = {.ptr = (const uint8_t *)"process", .len = 7};
        for (int i = 0; i < bench_ops_iters; i++) {
            GhosttySearch s = NULL;
            t0 = now_secs();
            ghostty_search_new(NULL, &s, term);
            ghostty_search_set(s, GHOSTTY_SEARCH_OPT_NEEDLE, &needle);
            ghostty_search_run(s);
            double dt = now_secs() - t0;
            if (dt < search_best) search_best = dt;
            ghostty_search_free(s);
        }

        /* 4. Resize/reflow shrink + grow */
        double reflow_best = 1e9;
        for (int i = 0; i < bench_ops_iters; i++) {
            t0 = now_secs();
            ghostty_terminal_resize(term, (uint16_t)(cols > 40 ? cols / 2 : 40), rows, 8, 16);
            ghostty_terminal_resize(term, cols, rows, 8, 16);
            double dt = now_secs() - t0;
            if (dt < reflow_best) reflow_best = dt;
        }

        printf("render_clean_us=%.2f render_dirty_us=%.2f fmt_plain_ms=%.3f fmt_vt_ms=%.3f search_ms=%.3f reflow_ms=%.3f\n",
               render_clean_us, render_dirty_us, fmt_plain_best * 1e3, fmt_vt_best * 1e3,
               search_best * 1e3, reflow_best * 1e3);

        ghostty_terminal_free(term);
        free(input);
        return 0;
    }

    GhosttyTerminal term = NULL;
    GhosttyResult rc = ghostty_terminal_new(NULL, &term, cols, rows);
    if (rc != GHOSTTY_SUCCESS) {
        fprintf(stderr, "error: ghostty_terminal_new returned %d\n", (int)rc);
        free(input);
        return 1;
    }

    PtyBuf pty = {0};
    ghostty_terminal_set(term, GHOSTTY_TERMINAL_OPT_USERDATA, &pty);
    ghostty_terminal_set(term, GHOSTTY_TERMINAL_OPT_WRITE_PTY, (const void *)on_write_pty);

    ghostty_terminal_vt_write(term, input, len);
    free(input);

    for (int r = 0; r < num_resizes; r++) {
        ghostty_terminal_resize(term, resize_cols[r], resize_rows[r], 8, 16);
    }

    if (scroll_spec) {
        GhosttyTerminalScrollViewport sv = {0};
        if (strcmp(scroll_spec, "top") == 0) {
            sv.tag = GHOSTTY_TERMINAL_SCROLL_VIEWPORT_TOP;
        } else if (strcmp(scroll_spec, "bottom") == 0) {
            sv.tag = GHOSTTY_TERMINAL_SCROLL_VIEWPORT_BOTTOM;
        } else if (strncmp(scroll_spec, "delta:", 6) == 0) {
            sv.tag = GHOSTTY_TERMINAL_SCROLL_VIEWPORT_DELTA;
            sv.value.delta = (ptrdiff_t)strtol(scroll_spec + 6, NULL, 10);
        } else if (strncmp(scroll_spec, "row:", 4) == 0) {
            sv.tag = GHOSTTY_TERMINAL_SCROLL_VIEWPORT_ROW;
            sv.value.row = (size_t)strtoul(scroll_spec + 4, NULL, 10);
        } else if (strncmp(scroll_spec, "prompt:", 7) == 0) {
            sv.tag = GHOSTTY_TERMINAL_SCROLL_VIEWPORT_DELTA_PROMPT;
            sv.value.delta_prompt = (ptrdiff_t)strtol(scroll_spec + 7, NULL, 10);
        }
        ghostty_terminal_scroll_viewport(term, sv);
    }

    uint16_t cx = 0, cy = 0, got_cols = 0, got_rows = 0;
    bool pending_wrap = false, cursor_vis = true, vp_active = true;
    uint8_t kitty_flags = 0;
    GhosttyTerminalScreen active_screen = GHOSTTY_TERMINAL_SCREEN_PRIMARY;
    GhosttyTerminalScrollbar sb = {0};
    size_t sb_rows = 0;
    ghostty_terminal_get(term, GHOSTTY_TERMINAL_DATA_COLS, &got_cols);
    ghostty_terminal_get(term, GHOSTTY_TERMINAL_DATA_ROWS, &got_rows);
    ghostty_terminal_get(term, GHOSTTY_TERMINAL_DATA_CURSOR_X, &cx);
    ghostty_terminal_get(term, GHOSTTY_TERMINAL_DATA_CURSOR_Y, &cy);
    ghostty_terminal_get(term, GHOSTTY_TERMINAL_DATA_CURSOR_PENDING_WRAP, &pending_wrap);
    ghostty_terminal_get(term, GHOSTTY_TERMINAL_DATA_SCROLLBACK_ROWS, &sb_rows);
    ghostty_terminal_get(term, GHOSTTY_TERMINAL_DATA_ACTIVE_SCREEN, &active_screen);
    ghostty_terminal_get(term, GHOSTTY_TERMINAL_DATA_CURSOR_VISIBLE, &cursor_vis);
    ghostty_terminal_get(term, GHOSTTY_TERMINAL_DATA_KITTY_KEYBOARD_FLAGS, &kitty_flags);
    ghostty_terminal_get(term, GHOSTTY_TERMINAL_DATA_SCROLLBAR, &sb);
    ghostty_terminal_get(term, GHOSTTY_TERMINAL_DATA_VIEWPORT_ACTIVE, &vp_active);

    printf("cols=%u rows=%u cursor=%u,%u pending_wrap=%d scrollback=%zu screen=%d vis=%d kitty=%u",
           (unsigned)got_cols, (unsigned)got_rows,
           (unsigned)cx, (unsigned)cy,
           pending_wrap ? 1 : 0, sb_rows,
           (int)active_screen, cursor_vis ? 1 : 0, (unsigned)kitty_flags);
    if (num_resizes > 0 || scroll_spec) {
        printf(" sb=%llu,%llu,%llu vp_active=%d",
               (unsigned long long)sb.total,
               (unsigned long long)sb.offset,
               (unsigned long long)sb.len,
               vp_active ? 1 : 0);
    }
    printf("\n");

    GhosttyFormatter fmt = NULL;
    rc = ghostty_formatter_terminal_new(NULL, &fmt, term);
    if (rc != GHOSTTY_SUCCESS) {
        fprintf(stderr, "error: ghostty_formatter_terminal_new returned %d\n", (int)rc);
        free(pty.data);
        ghostty_terminal_free(term);
        return 1;
    }

    uint8_t *buf = NULL;
    size_t out_len = 0;
    rc = ghostty_formatter_format_alloc(fmt, NULL, &buf, &out_len);
    if (rc != GHOSTTY_SUCCESS) {
        fprintf(stderr, "error: ghostty_formatter_format_alloc returned %d\n", (int)rc);
        ghostty_formatter_free(fmt);
        free(pty.data);
        ghostty_terminal_free(term);
        return 1;
    }
    printf("--- PLAIN ---\n");
    if (buf && out_len > 0) {
        fwrite(buf, 1, out_len, stdout);
    }
    printf("\n--- META ---\n");
    ghostty_free(NULL, buf, out_len);
    ghostty_formatter_free(fmt);

    if (dump_styles) {
        for (uint16_t y = 0; y < got_rows; y++) {
            GhosttyGridRef r0 = {0};
            GhosttyPoint pt0 = {
                .tag = GHOSTTY_POINT_TAG_ACTIVE,
                .value = {.coordinate = {.x = 0, .y = y}},
            };
            if (ghostty_terminal_grid_ref(term, pt0, &r0) != GHOSTTY_SUCCESS) continue;
            GhosttyRow row = 0;
            bool wrap = false;
            ghostty_grid_ref_row(&r0, &row);
            ghostty_row_get(row, GHOSTTY_ROW_DATA_WRAP, &wrap);
            if (wrap) {
                printf("row %u: wrap=1\n", (unsigned)y);
            }
            for (uint16_t x = 0; x < got_cols; x++) {
                GhosttyGridRef ref = {0};
                GhosttyPoint pt = {
                    .tag = GHOSTTY_POINT_TAG_ACTIVE,
                    .value = {.coordinate = {.x = x, .y = y}},
                };
                if (ghostty_terminal_grid_ref(term, pt, &ref) != GHOSTTY_SUCCESS) continue;
                GhosttyCell cell = 0;
                ghostty_grid_ref_cell(&ref, &cell);
                GhosttyCellWide wide = GHOSTTY_CELL_WIDE_NARROW;
                ghostty_cell_get(cell, GHOSTTY_CELL_DATA_WIDE, &wide);
                GhosttyCellContentTag ctag = GHOSTTY_CELL_CONTENT_CODEPOINT;
                ghostty_cell_get(cell, GHOSTTY_CELL_DATA_CONTENT_TAG, &ctag);
                GhosttyStyle st;
                ghostty_style_default(&st);
                ghostty_grid_ref_style(&ref, &st);
                bool inline_bg = (ctag == GHOSTTY_CELL_CONTENT_BG_COLOR_PALETTE ||
                                  ctag == GHOSTTY_CELL_CONTENT_BG_COLOR_RGB);
                bool non_default_style = !ghostty_style_is_default(&st);
                if (non_default_style || wide != GHOSTTY_CELL_WIDE_NARROW || inline_bg) {
                    printf("cell %u,%u: w=%d fg=", (unsigned)x, (unsigned)y, (int)wide);
                    print_color(st.fg_color);
                    printf(" bg=");
                    print_color(st.bg_color);
                    printf(" ul=");
                    print_color(st.underline_color);
                    printf(" flags=0x%04x", (unsigned)(st.flags & 0x07FF));
                    if (ctag == GHOSTTY_CELL_CONTENT_BG_COLOR_PALETTE) {
                        uint8_t idx = 0;
                        ghostty_cell_get(cell, GHOSTTY_CELL_DATA_COLOR_PALETTE, &idx);
                        printf(" ibg=p%u", (unsigned)idx);
                    } else if (ctag == GHOSTTY_CELL_CONTENT_BG_COLOR_RGB) {
                        GhosttyColorRgb rgb = {0, 0, 0};
                        ghostty_cell_get(cell, GHOSTTY_CELL_DATA_COLOR_RGB, &rgb);
                        printf(" ibg=#%02x%02x%02x", (unsigned)rgb.r, (unsigned)rgb.g, (unsigned)rgb.b);
                    }
                    printf("\n");
                }
            }
        }
    }

    if (dump_full) {
        /* RenderState differential dump */
        GhosttyRenderState rs = NULL;
        if (ghostty_render_state_new(NULL, &rs) == GHOSTTY_SUCCESS &&
            ghostty_render_state_update(rs, term) == GHOSTTY_SUCCESS) {
            GhosttyRenderStateDirty dirty = GHOSTTY_RENDER_STATE_DIRTY_FALSE;
            GhosttyRenderStateColors colors = GHOSTTY_INIT_SIZED(GhosttyRenderStateColors);
            GhosttyRenderStateCursor cursor = GHOSTTY_INIT_SIZED(GhosttyRenderStateCursor);
            uint16_t rcols = 0, rrows = 0;
            ghostty_render_state_get(rs, GHOSTTY_RENDER_STATE_DATA_DIRTY, &dirty);
            ghostty_render_state_get(rs, GHOSTTY_RENDER_STATE_DATA_COLS, &rcols);
            ghostty_render_state_get(rs, GHOSTTY_RENDER_STATE_DATA_ROWS, &rrows);
            ghostty_render_state_get(rs, GHOSTTY_RENDER_STATE_DATA_COLORS, &colors);
            ghostty_render_state_get(rs, GHOSTTY_RENDER_STATE_DATA_CURSOR, &cursor);
            printf("--- RENDER ---\n");
            printf("dirty=%d cols=%u rows=%u fg=#%02x%02x%02x bg=#%02x%02x%02x cur=%d,%d,%d,%d",
                   (int)dirty, (unsigned)rcols, (unsigned)rrows,
                   (unsigned)colors.foreground.r, (unsigned)colors.foreground.g, (unsigned)colors.foreground.b,
                   (unsigned)colors.background.r, (unsigned)colors.background.g, (unsigned)colors.background.b,
                   (int)cursor.visual_style, cursor.visible ? 1 : 0, cursor.blinking ? 1 : 0,
                   cursor.viewport_has_value ? 1 : 0);
            if (cursor.viewport_has_value) {
                printf("(%u,%u,wt=%d)", (unsigned)cursor.viewport_x, (unsigned)cursor.viewport_y,
                       cursor.wide_tail ? 1 : 0);
            }
            printf("\n");
            ghostty_render_state_free(rs);
        }

        /* Search differential dump (2-char needle avoids Ghostty vt-1.1.0's
         * strict `<` prune bug on 1-char matches at (0,0) on alt screen; see docs/EXCEPTIONS.md). */
        GhosttySearch search = NULL;
        if (ghostty_search_new(NULL, &search, term) == GHOSTTY_SUCCESS) {
            GhosttyString needle = {.ptr = (const uint8_t *)"ab", .len = 2};
            ghostty_search_set(search, GHOSTTY_SEARCH_OPT_NEEDLE, &needle);
            ghostty_search_run(search);
            size_t total = 0;
            ghostty_search_get(search, GHOSTTY_SEARCH_DATA_TOTAL_MATCHES, &total);
            printf("--- SEARCH ---\n");
            printf("needle=ab total=%zu\n", total);
            ghostty_search_free(search);
        }
    }

    if (pty.len > 0) {
        printf("--- PTY ---\n");
        print_escaped_pty(pty.data, pty.len);
    }
    free(pty.data);

    ghostty_terminal_free(term);
    return 0;
}
