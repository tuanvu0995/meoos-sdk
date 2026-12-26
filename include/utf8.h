/* UTF-8 for text that people type and see: strict decoding, display width, and putting characters
 * together from a stream of bytes (lib/utf8.c). File names and file contents are plain bytes to the
 * kernel; these functions are for the places that must not split or miscount a character: the line
 * editors of the shell and the wildcard matcher.
 *
 * "Strict" means exactly the well-formed sequences of the Unicode standard: no overlong forms, no
 * surrogates (U+D800 to U+DFFF), nothing above U+10FFFF. gfx_utf8_next() (gui/gfx.c) is the lenient
 * decoder for drawing: it turns anything it does not understand into U+FFFD and never rejects. */
#pragma once
#include <stdint.h>
#include <stdbool.h>

/* The character at s[0..n). Returns its length (1 to 4) and its code point; 0 when the bytes are the start
 * of a well-formed character that is not complete yet; -1 when they are not UTF-8. */
int utf8_decode(const char *s, int n, uint32_t *cp);

/* Columns the character takes on a terminal: 0 for combining marks and other zero-width characters, 2 for
 * wide East Asian characters and wide emoji, 1 otherwise. From the Unicode 13.0.0 data; the simplifications
 * are listed at the function. It uses nothing but its own tables, so any code may call it (shell, gui). */
int utf8_width(uint32_t cp);

/* Offset at which the last character of s[0..len) starts (len must be > 0). A byte that is not part of a
 * well-formed character counts as a character of its own. */
int utf8_last_char(const char *s, int len);

/* The same for what a person sees as one letter: a base character with the combining marks that follow
 * it ("a" + U+0301). *columns, when not NULL, gets the columns that unit takes. */
int utf8_last_unit(const char *s, int len, int *columns);

/* Characters arriving one byte at a time, for example from a keyboard or a serial line, where a
 * sequence can be split between two reads. Feed every byte >= 0x80 to utf8_feed(); when a byte < 0x80
 * arrives, call utf8_reset() and handle that byte as the key it is (so an unfinished sequence can never
 * swallow the key typed after it).
 * utf8_feed() returns the length of a character that is now complete (its bytes are in out, its code
 * point in *cp), or 0: the byte was stored, or it was dropped because it cannot be part of well-formed
 * UTF-8 (a stray continuation byte, an overlong form, a surrogate, a value above U+10FFFF). */
struct utf8_in { uint8_t n; char buf[4]; };
static inline void utf8_reset(struct utf8_in *u) { u->n = 0; }
int utf8_feed(struct utf8_in *u, int byte, char out[4], uint32_t *cp);
