/*
 * End-to-end C11 header & ABI link smoke test compiled directly against
 * Ghostty's unmodified <ghostty/vt.h> and linked against libnd7term_vt_abi
 * (both dynamically via .dylib/.so and statically via .a).
 */

#include <assert.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include <ghostty/vt.h>

static int g_bell_count = 0;
static char g_last_title[64] = {0};
static size_t g_pty_len = 0;
static uint8_t g_pty_buf[128] = {0};

static void on_bell(GhosttyTerminal terminal, void *userdata) {
  (void)terminal;
  (void)userdata;
  g_bell_count++;
}

static void on_title(GhosttyTerminal terminal, void *userdata) {
  (void)userdata;
  GhosttyString title = {0};
  if (ghostty_terminal_get(terminal, GHOSTTY_TERMINAL_DATA_TITLE, &title) ==
      GHOSTTY_SUCCESS) {
    size_t n = title.len < sizeof(g_last_title) - 1 ? title.len
                                                    : sizeof(g_last_title) - 1;
    memcpy(g_last_title, title.ptr, n);
    g_last_title[n] = '\0';
  }
}

static void on_write_pty(GhosttyTerminal terminal, void *userdata,
                         const uint8_t *data, size_t len) {
  (void)terminal;
  (void)userdata;
  size_t space = sizeof(g_pty_buf) - g_pty_len;
  size_t n = len < space ? len : space;
  memcpy(g_pty_buf + g_pty_len, data, n);
  g_pty_len += n;
}

static void check_build_info(void) {
  size_t major = 0, minor = 0, patch = 0;
  assert(ghostty_build_info(GHOSTTY_BUILD_INFO_VERSION_MAJOR, &major) ==
         GHOSTTY_SUCCESS);
  assert(ghostty_build_info(GHOSTTY_BUILD_INFO_VERSION_MINOR, &minor) ==
         GHOSTTY_SUCCESS);
  assert(ghostty_build_info(GHOSTTY_BUILD_INFO_VERSION_PATCH, &patch) ==
         GHOSTTY_SUCCESS);
  assert(major == GHOSTTY_VT_VERSION_MAJOR);
  assert(minor == GHOSTTY_VT_VERSION_MINOR);
  assert(patch == GHOSTTY_VT_VERSION_PATCH);
  assert(strcmp(ghostty_version(), GHOSTTY_VT_VERSION) == 0);

  bool kitty = true;
  assert(ghostty_build_info(GHOSTTY_BUILD_INFO_KITTY_GRAPHICS, &kitty) ==
         GHOSTTY_SUCCESS);
  assert(!kitty);

  bool render = false, search = false, sel = false, snap = false;
  assert(ghostty_build_info(GHOSTTY_BUILD_INFO_FEATURE_RENDER_STATE, &render) ==
         GHOSTTY_SUCCESS);
  assert(ghostty_build_info(GHOSTTY_BUILD_INFO_FEATURE_SEARCH, &search) ==
         GHOSTTY_SUCCESS);
  assert(ghostty_build_info(GHOSTTY_BUILD_INFO_FEATURE_SELECTION, &sel) ==
         GHOSTTY_SUCCESS);
  assert(ghostty_build_info(GHOSTTY_BUILD_INFO_FEATURE_SNAPSHOT, &snap) ==
         GHOSTTY_SUCCESS);
  assert(render && search && sel && snap);
}

static void check_terminal_render_formatter_selection_search_snapshot(void) {
  GhosttyTerminal term = NULL;
  assert(ghostty_terminal_new(NULL, &term, 40, 6) == GHOSTTY_SUCCESS);
  assert(ghostty_terminal_set(term, GHOSTTY_TERMINAL_OPT_BELL,
                              (const void *)on_bell) == GHOSTTY_SUCCESS);
  assert(ghostty_terminal_set(term, GHOSTTY_TERMINAL_OPT_TITLE_CHANGED,
                              (const void *)on_title) == GHOSTTY_SUCCESS);
  assert(ghostty_terminal_set(term, GHOSTTY_TERMINAL_OPT_WRITE_PTY,
                              (const void *)on_write_pty) == GHOSTTY_SUCCESS);

  const char *stream =
      "\x1b]0;ND7-Smoke\x07\x07\x1b[6n"
      "\x1b[1;38;2;10;20;30malpha\x1b[0m beta gamma\r\n"
      "second ALPHA line\r\n"
      "\x1b[?2027h"
      "\xf0\x9f\x87\xba\xf0\x9f\x87\xb8 ok";
  ghostty_terminal_vt_write(term, (const uint8_t *)stream, strlen(stream));
  assert(g_bell_count == 1);
  assert(strcmp(g_last_title, "ND7-Smoke") == 0);
  assert(g_pty_len == 6 && memcmp(g_pty_buf, "\x1b[1;1R", 6) == 0);

  /* Formatter: Plain, VT, HTML */
  GhosttyFormatter fmt = NULL;
  assert(ghostty_formatter_terminal_new(NULL, &fmt, term) == GHOSTTY_SUCCESS);
  uint8_t *plain = NULL;
  size_t plain_len = 0;
  assert(ghostty_formatter_format_alloc(fmt, NULL, &plain, &plain_len) ==
         GHOSTTY_SUCCESS);
  assert(plain != NULL && plain_len > 0);
  assert(strstr((const char *)plain, "alpha beta gamma") != NULL);
  ghostty_free(NULL, plain, plain_len);

  GhosttyFormatterFormat html_mode = GHOSTTY_FORMATTER_FORMAT_HTML;
  assert(ghostty_formatter_set(fmt, GHOSTTY_FORMATTER_OPT_EMIT, &html_mode) ==
         GHOSTTY_SUCCESS);
  uint8_t *html = NULL;
  size_t html_len = 0;
  assert(ghostty_formatter_format_alloc(fmt, NULL, &html, &html_len) ==
         GHOSTTY_SUCCESS);
  assert(html != NULL && strstr((const char *)html, "<style>") != NULL);
  ghostty_free(NULL, html, html_len);
  ghostty_formatter_free(fmt);

  /* RenderState */
  GhosttyRenderState rs = NULL;
  assert(ghostty_render_state_new(NULL, &rs) == GHOSTTY_SUCCESS);
  assert(ghostty_render_state_update(rs, term) == GHOSTTY_SUCCESS);
  GhosttyRenderStateDirty dirty = GHOSTTY_RENDER_STATE_DIRTY_FALSE;
  assert(ghostty_render_state_get(rs, GHOSTTY_RENDER_STATE_DATA_DIRTY,
                                  &dirty) == GHOSTTY_SUCCESS);
  assert(dirty == GHOSTTY_RENDER_STATE_DIRTY_FULL);

  GhosttyRenderStateRowIterator row_it = NULL;
  assert(ghostty_render_state_row_iterator_new(NULL, &row_it) ==
         GHOSTTY_SUCCESS);
  assert(ghostty_render_state_get(rs, GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR,
                                  &row_it) == GHOSTTY_SUCCESS);
  size_t row_count = 0;
  while (ghostty_render_state_row_iterator_next(row_it)) {
    row_count++;
  }
  assert(row_count == 6);
  ghostty_render_state_row_iterator_free(row_it);
  ghostty_render_state_free(rs);

  /* Selection: word at (6, 0) -> "beta" */
  GhosttyPoint pt = {
      .tag = GHOSTTY_POINT_TAG_ACTIVE,
      .value = {.coordinate = {.x = 6, .y = 0}},
  };
  GhosttyGridRef ref = {0};
  assert(ghostty_terminal_grid_ref(term, pt, &ref) == GHOSTTY_SUCCESS);
  GhosttyTerminalSelectWordOptions wopts =
      GHOSTTY_INIT_SIZED(GhosttyTerminalSelectWordOptions);
  wopts.ref = ref;
  GhosttySelection sel = {0};
  assert(ghostty_terminal_select_word(term, &wopts, &sel) == GHOSTTY_SUCCESS);
  assert(ghostty_terminal_set(term, GHOSTTY_TERMINAL_OPT_SELECTION, &sel) ==
         GHOSTTY_SUCCESS);

  /* Search: case-insensitive "alpha" -> 2 matches */
  GhosttySearch search = NULL;
  assert(ghostty_search_new(NULL, &search, term) == GHOSTTY_SUCCESS);
  GhosttyString needle = {.ptr = (const uint8_t *)"alpha", .len = 5};
  assert(ghostty_search_set(search, GHOSTTY_SEARCH_OPT_NEEDLE, &needle) ==
         GHOSTTY_SUCCESS);
  assert(ghostty_search_run(search) == GHOSTTY_SUCCESS);
  size_t total = 0;
  assert(ghostty_search_get(search, GHOSTTY_SEARCH_DATA_TOTAL_MATCHES,
                            &total) == GHOSTTY_SUCCESS);
  assert(total == 2);
  ghostty_search_free(search);

  /* Snapshot encode + decode round-trip */
  uint8_t *snap = NULL;
  size_t snap_len = 0;
  assert(ghostty_snapshot_encode_alloc(term, NULL, &snap, &snap_len) ==
         GHOSTTY_SUCCESS);
  assert(snap != NULL && snap_len > 8 && memcmp(snap, "GHOSTSNP", 8) == 0);

  GhosttySnapshotDecoder dec = NULL;
  assert(ghostty_snapshot_decoder_new_buf(NULL, &dec, snap, snap_len) ==
         GHOSTTY_SUCCESS);
  GhosttyTerminal restored = NULL;
  assert(ghostty_snapshot_decoder_decode(dec, &restored) == GHOSTTY_SUCCESS);
  assert(restored != NULL);

  GhosttyString rtitle = {0};
  assert(ghostty_terminal_get(restored, GHOSTTY_TERMINAL_DATA_TITLE, &rtitle) ==
         GHOSTTY_SUCCESS);
  assert(rtitle.len == 9 && memcmp(rtitle.ptr, "ND7-Smoke", 9) == 0);

  ghostty_terminal_free(restored);
  ghostty_snapshot_decoder_free(dec);
  ghostty_free(NULL, snap, snap_len);
  ghostty_terminal_free(term);
}

static void check_input_and_parsers(void) {
  /* Focus */
  uint8_t buf[64];
  size_t written = 0;
  assert(ghostty_focus_encode(GHOSTTY_FOCUS_GAINED, buf, sizeof(buf),
                              &written) == GHOSTTY_SUCCESS);
  assert(written == 3 && memcmp(buf, "\x1b[I", 3) == 0);

  /* Key encoder (Kitty Ctrl+C) */
  GhosttyKeyEncoder kenc = NULL;
  GhosttyKeyEvent kevt = NULL;
  assert(ghostty_key_encoder_new(NULL, &kenc) == GHOSTTY_SUCCESS);
  assert(ghostty_key_event_new(NULL, &kevt) == GHOSTTY_SUCCESS);
  uint8_t kflags = GHOSTTY_KITTY_KEY_DISAMBIGUATE;
  assert(ghostty_key_encoder_set(kenc, GHOSTTY_KEY_ENCODER_OPT_KITTY_FLAGS,
                                 &kflags) == GHOSTTY_SUCCESS);
  ghostty_key_event_set_action(kevt, GHOSTTY_KEY_ACTION_PRESS);
  ghostty_key_event_set_key(kevt, GHOSTTY_KEY_C);
  ghostty_key_event_set_mods(kevt, GHOSTTY_MODS_CTRL);
  ghostty_key_event_set_unshifted_codepoint(kevt, 'c');
  assert(ghostty_key_encoder_encode(kenc, kevt, buf, sizeof(buf), &written) ==
         GHOSTTY_SUCCESS);
  assert(written == 7 && memcmp(buf, "\x1b[99;5u", 7) == 0);
  ghostty_key_event_free(kevt);
  ghostty_key_encoder_free(kenc);

  /* Mouse encoder (SGR left press) */
  GhosttyMouseEncoder menc = NULL;
  GhosttyMouseEvent mevt = NULL;
  assert(ghostty_mouse_encoder_new(NULL, &menc) == GHOSTTY_SUCCESS);
  assert(ghostty_mouse_event_new(NULL, &mevt) == GHOSTTY_SUCCESS);
  GhosttyMouseTrackingMode mmode = GHOSTTY_MOUSE_TRACKING_NORMAL;
  GhosttyMouseFormat mfmt = GHOSTTY_MOUSE_FORMAT_SGR;
  GhosttyMouseEncoderSize msize = {
      .size = sizeof(GhosttyMouseEncoderSize),
      .screen_width = 800,
      .screen_height = 480,
      .cell_width = 10,
      .cell_height = 20,
      .padding_top = 0,
      .padding_bottom = 0,
      .padding_left = 0,
      .padding_right = 0,
  };
  assert(ghostty_mouse_encoder_set(menc, GHOSTTY_MOUSE_ENCODER_OPT_EVENT,
                                   &mmode) == GHOSTTY_SUCCESS);
  assert(ghostty_mouse_encoder_set(menc, GHOSTTY_MOUSE_ENCODER_OPT_FORMAT,
                                   &mfmt) == GHOSTTY_SUCCESS);
  assert(ghostty_mouse_encoder_set(menc, GHOSTTY_MOUSE_ENCODER_OPT_SIZE,
                                   &msize) == GHOSTTY_SUCCESS);
  ghostty_mouse_event_set_action(mevt, GHOSTTY_MOUSE_ACTION_PRESS);
  ghostty_mouse_event_set_button(mevt, GHOSTTY_MOUSE_BUTTON_LEFT);
  ghostty_mouse_event_set_position(mevt,
                                   (GhosttyMousePosition){.x = 25.0f, .y = 45.0f});
  assert(ghostty_mouse_encoder_encode(menc, mevt, buf, sizeof(buf), &written) ==
         GHOSTTY_SUCCESS);
  assert(written == 9 && memcmp(buf, "\x1b[<0;3;3M", 9) == 0);
  ghostty_mouse_event_free(mevt);
  ghostty_mouse_encoder_free(menc);

  /* Color */
  GhosttyColorRgb rgb = {0};
  assert(ghostty_color_parse("rebeccapurple", 13, &rgb) == GHOSTTY_SUCCESS);
  assert(rgb.r == 0x66 && rgb.g == 0x33 && rgb.b == 0x99);
}

int main(void) {
  check_build_info();
  check_terminal_render_formatter_selection_search_snapshot();
  check_input_and_parsers();
  printf("c_smoke: ALL CHECKS PASSED\n");
  return 0;
}
