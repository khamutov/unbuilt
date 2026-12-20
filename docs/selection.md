# The selected element

A reviewer who says "this one" has clicked an element on a board. The board tells `unbuilt serve` which element, the server keeps it in memory, and a coding agent asks for it with `unbuilt selection`. The reviewer does not copy a selector, and the agent does not guess.

A selection is not a comment. It has no text, no status and no replies, and nothing is written to the design folder. A comment is for a change to make later, and a selection is for "this" now. To leave a note that lasts, use [a comment](comments.md).

## What a board does

Selecting needs no mode. A click on an element of a screen selects it, and a drag still pans the board. [A press that moves 4 pixels is a drag](boards.md#gestures).

- **The outline.** The selected element has a steady box in the tool's blue, with a tint inside and a halo outside, and a label with the element's short selector, as `a.al-day__action`. The label is above the box, and inside it where the board ends above the box. The outline under the pointer in comment mode is a bare box that moves with the pointer, so the two do not look alike.
- **One at a time.** A second click selects the second element and drops the first. A click always tells the server, even on the element that the board already shows as selected, so the latest click on any board is the selection that the server holds.
- **Clearing.** Esc clears it. So does a click on the ground or on the text of a state, anywhere that is not an element of a screen. A click on the toolbar, the list of screens or the list of comments keeps it. Esc closes the list of boards first if it is open, then drops an open comment form, then leaves comment mode, and only then clears the selection.
- **Following.** The box is placed from the element's own box, so it stays on the element through a pan, a zoom, and a frame above it that grows. When a change to the folder draws the screen again, the board finds the element again in the new page by its selector and its place among the matches, as [the source finder](comments.md#finding-the-element-in-the-source) does. When the element is gone, the selection ends and the server is told.
- **The theme.** When the Theme switch shows the other theme, the selection moves to the same element in the other theme's frame. The server is told the new theme. When that page has not loaded yet, the box waits and appears when it has.
- **Comment mode.** A click in comment mode adds a comment, as it did. It leaves a selection that was made before as it is.
- **A board that cannot save.** A board that is not served by `unbuilt serve`, such as one opened from disk or from a static server, selects nothing, because no server would hear of it. The same rule turns off **Comment** there.
- **Closing.** A board that is closed or reloaded clears the selection that it told the server, and only that one. When another board has selected something since, the server holds that board's selection, and the clear leaves it.

## The endpoint

The server answers at `/__selection`, beside `/__comments/`. It holds at most one selection, in memory. A restart of the server holds none.

| Method | What it does |
|---|---|
| `GET`, `HEAD` | Reads the selection. |
| `PUT` | Replaces it with the one in the body. |
| `DELETE` | Clears it, when the board that the address names made it. Clearing when nothing is selected is no error. |

The server holds one selection for every board that is open, so a `DELETE` says which board is clearing, in the query of its address: `DELETE /__selection?product=almanac&board=month`. The server clears the selection when its `product` and `board` are those, and leaves it when they are not, so a board that closes does not take away what another board selected after it. Its answer is a 200 either way, and says what is held now. Both names are needed, each once, and the server refuses an address that has other keys.

Every answer, to a read and to a write, is JSON of one shape:

```json
{"unbuilt":"0.5.3","folder":"/work/design","selection":{"product":"almanac","board":"month","flow":"month-notes","screen":"month-notes.html","width":1280,"theme":"dark","target":"a.al-day__action","target_text":"Write","target_nth":4,"target_of":10}}
```

`unbuilt` is the release of the server, `folder` is the real path of the folder it serves, and `selection` is `null` when nothing is selected. Only `unbuilt serve` answers like this, so a client that finds the key `unbuilt` knows what it talks to, and a client that compares `folder` with its own folder knows it is not reading the selection of another project. `unbuilt selection` does both.

### The body of a `PUT`

The body is one JSON object, at most 16384 bytes, with these keys and no other.

| Key | Type | Meaning |
|---|---|---|
| `product`, `board` | Strings | The board's names, as in `almanac/boards/month.html`. The board must have a page. |
| `flow` | String | The `id` of the state that holds the frame. |
| `screen` | String | The screen page of the frame, as `month-notes.html`. |
| `width` | A whole number | The width of the frame. |
| `theme` | `"light"` or `"dark"` | The theme the frame was in force in. |
| `target` | A string | A short selector of the element, as [a comment's `target`](comments.md#the-comment-file) is. It is not empty. At most 200 characters. |
| `target_text` | A string | The start of the element's text. Optional. At most 120 characters. |
| `target_nth`, `target_of` | Whole numbers | The place of the element among the `target_of` elements that `target` matches, from 1. Optional, and both or neither. |

The server shapes `target` and `target_text` as it does for a comment, so a selection that names an element the same way as a comment finds it the same way. A selection has no point, because it names an element and not a spot in it.

### What the server refuses

An error answers `{"error":"<a sentence>"}`, and the sentence never quotes a header or the body. A refused write leaves the selection that was held. The checks are those of [a comment's write](comments.md#what-the-server-refuses), with the header `X-Design-Selection: 1` where a comment has `X-Design-Comments: 1`.

| Status | When |
|---|---|
| 403 | `Host` is not this server, on any request when bound to loopback. |
| 403 | `Origin` names another site, on any request when bound to loopback. `PUT` and `DELETE` need an `Origin` that is this server on loopback; `GET` may have none. Non-loopback bindings relax `Host` and `Origin` checks. |
| 405 | A method other than `GET`, `HEAD`, `PUT` or `DELETE`. An `Allow` header names these four. |
| 415 | A `PUT` whose `Content-Type` is not `application/json`. |
| 403 | A `PUT` or a `DELETE` with no `X-Design-Selection: 1`. |
| 411 | A `PUT` whose body is chunked or has no `Content-Length`. |
| 400 | `Content-Length` is not a number, the body is shorter than it says, is not a JSON object, or holds a key or a value that does not fit. |
| 400 | A `DELETE` whose address does not name a product and a board, each once, or names one that is no name this design uses. |
| 413 | `Content-Length` is over 16384. The body is not read. |
| 404 | The product or the board has no page. |

A page of another site cannot write, because the server sends no `Access-Control-Allow-` header and the `X-Design-Selection` header needs one.

## The command

```
unbuilt selection DIR [PORT] [--json]
```

`DIR` is the design folder that the server serves, and `PORT` is the port of `unbuilt serve`, 8765 when it is not given. The command asks `127.0.0.1` with `GET /__selection`, reads the screen file named by the selection, and finds the element in it by the same rules as `unbuilt comments list`. It starts no server and looks for none, so it needs the port.

```
almanac/month  selected element
  board file:  almanac/boards/month.html
  flow:        month-notes
  screen file: almanac/screens/month-notes.html
  frame:       1280 px wide, dark theme
  target:      a.al-day__action
  target text: Write
  which:       number 4 of the 10 elements that the target matches
  element at:  almanac/screens/month-notes.html:50:86
  markup:
    <a class="al-day__action text-label-m" href="#" title="Not drawn yet">Write</a>
```

Paths are from the folder you run the command in. `element at` is the screen file with the line and the column of the element's start tag, in the form that an editor or a terminal opens. A line under it says when the page has changed since the selection, as [`comments list`](comments.md#the-commands) does, and the row says `not found:` and why when the element is gone. The selection is still printed then, because the reviewer did say which one they meant.

The markup runs from the start tag to the end tag, with the page's own line breaks and indentation, for an element whose end tag the page writes or that HTML closes by itself, such as a `li`. A void element, as `img`, is its one tag. An element of more than 40 lines is cut after the fortieth, with a mark that says how many lines were left out and where the element ends:

```
    [cut: 12 more lines down to line 91 of the file]
```

With nothing selected, the command prints one line and exits with 0:

```
Nothing is selected on 127.0.0.1:8765. A reviewer selects an element by clicking it on a board.
```

### As JSON

`--json` prints the selection as one object, with the keys of the endpoint's `selection` and then the files and the element, or `null` when nothing is selected. When the element is not found, `source` is `{"error"}` and `markup` is `null`. `how` is `at_its_place`, `shifted`, `by_text` or `reworded`, as in [`comments list --json`](comments.md#the-commands). `markup.omitted_lines` is the number of lines the cut left out, and 0 when there was none.

```json
{
  "product": "almanac",
  "board": "month",
  "flow": "month-notes",
  "screen": "month-notes.html",
  "width": 1280,
  "theme": "dark",
  "target": "a.al-day__action",
  "target_text": "Write",
  "target_nth": 4,
  "target_of": 10,
  "board_file": "almanac/boards/month.html",
  "screen_file": "almanac/screens/month-notes.html",
  "source": {
    "file": "almanac/screens/month-notes.html",
    "line": 50,
    "column": 86,
    "how": "at_its_place",
    "note": null
  },
  "markup": {
    "text": "<a class=\"al-day__action text-label-m\" href=\"#\" title=\"Not drawn yet\">Write</a>",
    "first_line": 50,
    "last_line": 50,
    "omitted_lines": 0
  }
}
```

### Exit codes

| Exit code | When |
|---|---|
| 0 | The server answered, with a selection or with none. |
| 1 | Nothing answers on the port, what answers is not `unbuilt serve` of this release, or the server serves another folder than `DIR`. The command prints `error:` and the reason, and the reason names the command that starts the right server, as `unbuilt serve DIR PORT`. |
| 2 | `DIR` is not a folder, or the command line is not understood. |

The folders are compared by real path, so `.`, `../design` and a link to the folder are the same folder. A server of another folder answers with its own selection, and acting on that would be acting on another project, so the command refuses it and names the folder that server serves.

## For a coding agent

[`unbuilt guide`](../README.md#working-with-a-coding-agent) tells an agent to run `unbuilt selection` when the reviewer says "this", "this one", "the selected one" or "here", to open the file at `element at`, and not to act on a selection that is not there or that comes from another folder. The guide's commands are held to the tool's, so a command the guide names that the tool does not have fails the tests.

## Limits

- **One selection for a server.** Two boards open in two windows share it, and the latest click wins. A board that closes, or that clears, takes away only the selection that it made, so a window that closes leaves what another board selected after it. Two windows of the same board are one board to the server, and the clear of one takes away what the other selected.
- **The server must run.** The selection lives in the server's memory and only there. It is not kept across a restart, and `unbuilt selection` finds nothing when no server runs.
- **A port is needed.** The command does not look for a running server. A server on another port than the one given is not found, and one that serves another folder is refused.
- **The source, not the browser.** The command finds the element in the screen file on disk, so an element that a script of the page makes has no line, and the row says so.
