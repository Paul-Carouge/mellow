# 0064. Rounded interface fonts: M PLUS Rounded 1c for text, Baloo 2 for titles

- Status: Accepted
- Date: 2026-12-08
- Supersedes: the single-family rule of DESIGN.md §2.4 (Figtree everywhere, v0.3) and the "no second display face" line of [ADR-0022](0022-give-mellow-its-own-visual-language-on-a-familiar-layout.md)

## Context
The owner wants a softer interface, in the spirit of the game UIs they collect (rounded shapes, pill buttons, chunky friendly titles), and asked for a rounder font. Figtree is geometric but its terminals are cut flat. A mockup applied four options to Mellow's real screens at their real sizes (messages 16 px, timestamps 12 px, dialog, buttons): Figtree, M PLUS Rounded 1c everywhere, Baloo 2 titles with M PLUS text, Zen Maru Gothic everywhere. M PLUS Rounded 1c read best at small sizes; Zen Maru Gothic confused `I`, `l` and `|` and draws smaller letters; Baloo 2 is too heavy for long messages but the softest for titles. The owner chose Baloo 2 for titles and M PLUS Rounded 1c for the rest (2026-12-08).

## Decision
- **`font.family.sans` is M PLUS Rounded 1c**: every text that is not a title (messages, names, labels, menus, fields, badges, the invite code). **`font.family.heading` is Baloo 2**: `type.display`, `type.heading-xl`, `heading-lg`, `heading-md` and `type.button`. Markdown headings inside messages stay in M PLUS, so a message keeps one family.
- Both are SIL OFL 1.1 without a Reserved Font Name, **bundled** in both clients (never loaded from Google at runtime), cut down by `design/fonts/make-fonts.py` to what Figtree covered (Latin with its accents, punctuation, currency): about 78 KB per M PLUS face instead of 3.3 MB, 109 KB for Baloo 2's variable font. Greek, Cyrillic and Vietnamese fall back to the system's fonts, as they did with Figtree.
- **M PLUS has no italic and no 600.** The script writes slanted copies (11°) of its Regular and Bold, which both clients use so italics match; browsers draw `font.weight.semibold` with the 700, and the desktop embeds the Bold relabelled 600 so every platform's font matching lands on the same face.
- Baloo 2's letters are smaller than M PLUS's at the same size: `heading-lg` goes from 20 to 22 px, `heading-md` from 16 to 17 px at 700, `type.button` from 14 to 15 px at 700, each keeping its line box. Display sizes lose their negative tracking (Baloo 2 is already tight).

## Consequences
- The first screen preloads one 76 KB face (M PLUS Regular) instead of Figtree's 63 KB; other weights, the italics and Baloo 2 load when shown.
- The desktop binary embeds 13 faces (about 1 MB with Source Code Pro).
- Rebuilding the fonts needs the five upstream files listed in `design/fonts/README.md` and fontTools.
- A combining accent (U+0300–036F) is not in the cut-down fonts: decomposed text draws its marks from a fallback font. Mellow's text arrives precomposed.
