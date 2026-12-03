# The token source

The token source of a product is one JSON file, `<product>.tokens.json`, in the [Design Tokens Format Module 2025.10](https://www.designtokens.org/tr/2025.10/format/) of the Design Tokens Community Group. `unbuilt generate` reads it and writes the files that the [emitters](#what-each-emitter-writes) make. The example source is [`examples/almanac/almanac.tokens.json`](../examples/almanac/almanac.tokens.json).

The reader takes a subset of the format and two departures from it. It refuses whatever else it finds, with a message that names the token, so nothing in the source is dropped without a word.

## The two layers

The root of the source holds two groups, `raw` and `semantic`, and may hold a `$description`. Both groups are required, and any other key at the root is refused.

- A raw token holds a value. It has one value in both themes, aliases only raw tokens, and is never a text style.
- A semantic token is what the pages and the app name. Its value is an alias of another token, raw or semantic, and never a value of its own. A text style is a semantic token whose four parts are each an alias. A semantic token may have a dark value, and a text style may not.

```json
"semantic": {
  "bg": {
    "$type": "color",
    "page": {"$value": "{raw.color.paper.100}", "$extensions": {"mode": {"dark": "{raw.color.navy.950}"}}},
```

A group may hold `$type`, which every token below it takes, and `$description`. The raw page shows the description of a group such as `raw.color.paper` under its heading. Each token page shows the description of its layer as its lede.

## How a token is named

An alias is a string that holds the whole path of a token in braces, such as `"{raw.color.paper.100}"`. A name in a path may not hold `{`, `}` or `.`.

| Token | CSS name |
|---|---|
| A semantic token that is not a text style, such as `semantic.bg.page` | The custom property `--bg-page`, which is the path below `semantic` joined with dashes. |
| A text style, such as `semantic.text-style.title-l` | The class `.text-title-l`, which is `text-` and the last name of the path. |
| A raw token | None. Only the raw page shows it. |

Each semantic token needs a CSS name of its own. The reader refuses two text styles whose paths end in the same name, such as `semantic.text-style.title-l` and `semantic.text-style.card.title-l`, because both would write `.text-title-l`. It also refuses two tokens whose paths join to one custom property, such as `semantic.bg.page` and `semantic.bg-page`, because both would write `--bg-page`.

## The types the reader accepts

A token takes its `$type` from itself or from the nearest group above it. A token with neither must be an alias, and takes the type of the token it names.

| `$type` | `$value` |
|---|---|
| `color` | An object with `colorSpace`, `components`, `hex` and an optional `alpha`. `colorSpace` is `"srgb"`. `components` is three numbers from 0 to 1. `hex` is `#` and six lowercase hex digits, and it must be the same color as `components`, each component times 255 and rounded. `alpha` is a number from 0 to 1. |
| `dimension` | An object with `value`, a number, and `unit`, `"px"` or `"rem"`. |
| `fontFamily` | A name, or a list of names. |
| `fontWeight` | A whole number from 1 to 1000. A name such as `bold` is refused. |
| `number` | A number. |
| `shadow` | One layer or a list of layers. A layer has `color`, `offsetX`, `offsetY`, `blur` and `spread`, and may have `inset`, `true` or `false`. |
| `typography` | An object with exactly `fontFamily`, `fontSize`, `fontWeight` and `lineHeight`. `lineHeight` is a dimension. |

A part of a shadow or of a text style may be an alias, which must name a token of the type that the part takes.

## A dark value

A semantic token's `$value` is its light value. Its dark value is the alias in `$extensions.mode.dark`:

```json
"surface": {"$value": "{raw.color.paper.50}", "$extensions": {"mode": {"dark": "{raw.color.navy.900}"}}}
```

`mode` holds only `dark`. A token with no dark value has its light value in both themes. Any other key under `$extensions` is kept in the file and ignored.

## Where the source departs from the format

| Departure | Why |
|---|---|
| A token keeps its dark value in `$extensions.mode.dark`. | The format gives a token one value. Its Resolver Module gives a second theme by a second file. One file keeps both values of a token side by side, and a tool that ignores the extension reads a valid file of the light theme. The key is `mode`, the key of Terrazzo's older mode support. |
| `lineHeight` in a text style is a dimension, such as `{"value": 20, "unit": "px"}`. | The format makes it a number that multiplies the font size. A line height in whole pixels that is not a multiple of the size, such as 36px at 28px, does not come back exact from a multiplier. |

## What the reader refuses

The reader refuses each of these. `generate` then prints the message, exits with 2 and writes no file.

- The keys `$ref`, `$extends`, `$root` and `$deprecated`, and any key that starts with `$` and is not `$type`, `$value`, `$description` or `$extensions`.
- A `$type` that is not one of the seven above, such as `duration`, `cubicBezier`, `border`, `transition`, `gradient` or `strokeStyle`.
- A value that does not fit its type, such as a `colorSpace` other than `srgb`, or a `hex` that is not the color of `components`.
- A token that also holds tokens, and a `$value` on `raw` or `semantic` itself.
- An alias of a token that does not exist, of a token of another type, or that leads back to itself.
- A raw token with a dark value, a raw token that aliases a semantic token, and a text style in the raw layer.
- A semantic token with a value of its own, and a text style with a dark value.
- Two semantic tokens that write one class or one custom property. The message names both.

A message names the token first:

```
error: semantic.bg.page: a semantic token aliases a raw token and holds no value of its own
```

## The command line

Give `unbuilt generate` the design folder, and it writes everything for every product that `unbuilt.toml` names:

```sh
unbuilt generate .
```

For each product it reads the token source and writes the CSS, the two token pages, the header of every page, and the copies the file names. [What `generate DIR` reads and writes](design-folder.md#what-generate-dir-reads-and-writes) lists the files. `--check` writes nothing and says which files are stale:

```sh
unbuilt generate . --check
```

| Exit code | When |
|---|---|
| 0 | Every file is written or current. |
| 1 | `--check` found a file that differs. It prints `STALE` before each one. |
| 2 | The arguments fit neither form, `unbuilt.toml` is missing or refused or names another release, a source or a page is refused, or a file cannot be read or written. Nothing is written. |

### The file form

The low-level form takes one token source and the files to write. It does not read `unbuilt.toml`, so the [release](design-folder.md#the-release) in it does not apply. Use it for a layout that the folder form does not fit. The source is a file, and the command needs at least one `--write` or `--chrome`:

```
unbuilt generate SOURCE --write EMITTER=PATH... [--chrome DIR...] [--title TEXT] [--check]
```

`--write EMITTER=PATH` names an emitter and the file it writes. It may repeat, so one emitter may write two files. `--chrome DIR` names a product folder. The run writes the header between the chrome markers of its pages, and `site.css`, `board.css` and `board.js` at its root. `--title TEXT` names the product in the header and in the title of the two token pages. Without it, the name is the name before `.tokens.json` with a capital. The file form does not read `unbuilt.toml`, so for a product whose table there has a [`title`](design-folder.md#the-title), give the same text here, and both forms write the same bytes. From `examples/`, this writes what `unbuilt generate .` writes for Almanac:

```sh
unbuilt generate almanac/almanac.tokens.json \
	--write css=almanac/tokens.css --write themes=almanac/themes.css \
	--write raw-page=almanac/raw.html --write semantic-page=almanac/semantic.html \
	--chrome almanac
```

Give a folder together with `--write`, `--chrome` or `--title`, or a file with neither `--write` nor `--chrome`, and `generate` exits with 2 and says which form takes which arguments. A `--title` that is empty, that is only spaces, that has a line break in it, or that is longer than 80 characters is refused with exit code 2 and writes nothing. A token source that is not there is read as a file, so the message is `could not read` and its path.

## What each emitter writes

The folder form writes each emitter's file beside the token source, and the file form writes it where `--write` says. Each file starts with the line that says it is generated. [What a product provides](design-folder.md#what-a-product-provides) says why the names of the four are fixed.

| Emitter | What it writes |
|---|---|
| `css` | The file an app loads. A `:root` rule with `color-scheme: light dark` and a custom property for each semantic token, in its light value. A `@media (prefers-color-scheme: dark)` rule with the tokens that have a dark value of their own. A class for each text style, with the `font` shorthand. |
| `themes` | The file the design pages load after the CSS. The tokens that have a dark value, once for each theme, under rules that pin that theme. Then the rules that hide a board's frames of the theme that is not in force. |
| `raw-page` | The page of the raw tokens. A table for each of the groups `raw.color`, `raw.shadow`, `raw.font` and `raw.size`, with each token's sample, its value, and the semantic tokens that use it. A raw token in another group is not drawn. |
| `semantic-page` | The page of the semantic tokens. Colors and shadows with their light and their dark value, each drawn on its theme's ground. Then the fonts and lengths, and the text styles, each set in its own class. |

The `css` emitter writes a color as `#rrggbb`, or as `rgb(r g b / alpha)` when it is not opaque, and a zero length as `0`. A text style whose family aliases a semantic token keeps it as a `var()`, so one change of the family reaches every style. From the Almanac source it writes:

```css
:root {
  color-scheme: light dark;

  --bg-page: #f6f4ee;
  --bg-surface: #fffdf8;
  ...
}

@media (prefers-color-scheme: dark) {
  :root {
    --bg-page: #0c1424;
    --bg-surface: #111c31;
    ...
  }
}

.text-title-l { font: 700 28px/36px var(--font-sans); }
```

The `themes` emitter pins a theme in three ways. The selectors of the dark block are:

```css
[data-theme="dark"],
html:has(#pin-dark:target),
html:has(#theme-dark:checked) {
  color-scheme: dark;
```

`data-theme="dark"` draws one element and its children dark. `#pin-dark:target` draws a page dark when its address ends in `#pin-dark` and it holds an element with the id `pin-dark`. `#theme-dark:checked` follows the Theme switch in the header. The light block is the same with `light`. See [the theme and zoom switches](boards.md#the-theme-and-zoom-switches).
