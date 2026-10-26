# ADR-171: A literal brace in a template is escaped, as a backtick is

**Date:** 2026-10-26 · **Status:** accepted

## Context

A brace is structure in a template: `{` opens a capture and `}` closes one. A
brace the *input* has could not be written: `\{` was `I030: invalid escape`,
and the workaround was a capture, `{l:one_of("{")}`, which matches the brace but
adds a field nobody wanted. AoC 2023 day 19's parts are a record in braces on
every line. [Handover 33](../handovers/33-what-the-docs-pass-left.md) item 20
asked for `\{` and `\}`. The user chose both, over `\{` alone or neither.

The handover expected a change to the outer lexer as well. There was none to
make: `praxis_syntax::template`'s one rule for where a template ends already
lets `\` hide the next scalar, so `\{` never opened a capture there. The
"unterminated text literal" a first probe reported came from the probe's
*input string*, `"a{b 3"`, whose `{` opens an interpolation hole. The whole
refusal was the interior scanner's escape table.

## Decision

### 1. `\{` and `\}` are a literal brace

In `praxis_input_parser::scan`'s escape table, beside `` \` `` and `\\`: the same
treatment for the same reason — a character that is structure in the template
is written escaped when it is text. The escaped brace is literal text and adds
no field; a capture right beside it is still a capture, so
`` `\{{a:int},{b:int}\}` `` reads `{3,4}` as two fields.

### 2. Both, though a lone `}` was already literal

A `}` with no capture open has always been text, and still is — no program
changes meaning. `\}` is added anyway, so the pair is symmetric and a reader of
`` `\{{a:int}\}` `` does not have to know which brace needs it. A text literal
takes `\{` for its interpolation hole already, so the two escapes are the same
across the language.

## Consequences

- No outer-lexer change; the scanner's table gains two characters.
- The VS Code grammar's template-escape rule paints both. Its gate,
  `grammar::the_template_escapes_are_the_ones_the_scanner_accepts`, listed `{`
  and `}` among the near-misses a pattern must not claim; that half is now wrong
  and is removed, and the gate gains the other direction — every escape the
  scanner takes is one the grammar paints — so the next escape added to the
  language and not to the grammar fails it.
- templates.md's Escapes paragraph gains both with an example; the grammar
  appendix's "There is no escape for `{` or `}`" and design §7.2 follow.

**The gates.** `scan::an_escaped_brace_is_literal_text_beside_a_capture`,
`jit::a_template_reads_an_escaped_brace_as_text` and the grammar gate's new
accepted-implies-painted loop failed before this change.
`tests/aoc-corpus/adr171_template_brace_escapes.px` reads AoC 2023 day 19's parts
from the puzzle's example and sums the accepted ones to its answer, 19114.
