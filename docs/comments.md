# Review comments

A reviewer pins a comment on a screen of a board and writes what should change. A coding agent reads the open comments, changes the pages, and answers each comment. Both work on the same file in git. `unbuilt serve` saves what the reviewer writes, and `unbuilt comments` is the agent's side.

## The comment file

The comments of a board are one file, `<product>/comments/<board>.jsonl`, such as `almanac/comments/month.jsonl` for `almanac/boards/month.html`. A board with no file has no comments. Commit the file with the change that answers it.

- Each line is one JSON object in UTF-8, and each line ends with a newline. The comments are in the order of their `id`.
- The keys of a comment are, in this order, `id`, `status`, `flow`, `screen`, `width`, `theme`, `x`, `y`, `target`, `target_text`, `target_nth`, `target_of`, `text`, `at`, `replies`. A line that lacks a key or holds another key is broken.
- A reply has the keys `at`, `by`, `text`, in this order.
- The tool writes compact JSON. Reading a file that the tool wrote and writing it back gives the same bytes, so a change to one comment changes one line.
- The tool writes the whole file to `.<board>.jsonl.<pid>-<n>.tmp` in the same folder and renames it over the old one, so a reader sees the old file or the new one. When no comment is left, it removes the file.

```json
{"id":1,"status":"open","flow":"month-notes","screen":"month-notes.html","width":1280,"theme":"dark","x":120,"y":340,"target":"a.al-day__action","target_text":"Edit","target_nth":2,"target_of":10,"text":"Make the Edit link bigger","at":"2026-12-03T18:04:45Z","replies":[]}
```

| Key | Type | Meaning |
|---|---|---|
| `id` | A whole number from 1 to 1000000000 | The number on the pin. No two comments of a file share one, and a number is not used again while the file exists. See [the deleted number](#the-deleted-number). |
| `status` | `"open"` or `"resolved"` | A new comment is open. |
| `flow` | A string | The `id` of the state, the `section.board-flow`, that the pin is in. A letter or a digit, then letters, digits and `_ . : -`, at most 100 characters. |
| `screen` | A string or `null` | The file name of the screen page that the pin is on, such as `"month-notes.html"`. `null` for a pin on the board outside any frame. |
| `width` | A whole number from 1 to 100000, or `null` | The `width` of the iframe the pin is on. |
| `theme` | `"light"`, `"dark"` or `null` | The `data-pin` of that iframe. |
| `x`, `y` | Whole numbers from -10000000 to 10000000 | The point. See [what a pin records](#what-a-pin-records). |
| `target` | A string | A short selector for the element under the pin, or `""`. One line, at most 200 characters. |
| `target_text` | A string | The visible text of that element, or `""`. One line, at most 120 characters. |
| `target_nth`, `target_of` | Whole numbers, or `null` | Which element `target` means. `target_of` is how many elements of the screen's document `target` matched when the pin was dropped, from 1 to 100000, and `target_nth` is the place of the element under the pin among them, in document order, from 1 to `target_of`. Both are `null` for a pin on the board and for a `target` that is `""`, and both are numbers otherwise. |
| `text` | A string | What the reviewer wrote. 1 to 4000 characters that are not all white space. A line break and a tab are allowed, and no other control character. |
| `at` | A string | When the comment was made, in UTC, as `2026-12-03T18:04:45Z`. The server or the command sets it. |
| `replies` | A list | The replies, oldest first, at most 200. `by` is `"reviewer"` or `"agent"`. |

`screen`, `width` and `theme` are all set or all `null`. A file holds at most 2000 comments. It holds no name or email of a person, only `reviewer` and `agent`.

### The deleted number

A new comment takes one more than the largest number the file has held. When the comment with the largest number is deleted, the file keeps that number on a last line, `{"deleted":3}`, so the next comment takes 4. The line goes when a comment above it exists. Deleting a comment that has a larger number after it writes no such line. The line is the last of the file, and its number is above every comment's. When the last comment of a file is deleted, the file is removed, and the numbers start again at 1.

## What a pin records

A comment has one of two shapes.

| Shape | `screen`, `width`, `theme` | `x`, `y` |
|---|---|---|
| On a screen | The screen page, the width and the theme of one frame of the state. | The point inside the screen, in the screen's own CSS pixels, from its top-left corner. |
| On the board | All three are `null`. | The point from the top-left corner of the state's box, in the canvas's layout pixels. |

`target`, `target_text`, `target_nth` and `target_of` help an agent find the element in the screen's markup. `board.js` writes `target` as the tag of the element under the click, with its `id` and its first two classes, as in `a.al-day__action`. It leaves out a class that starts with `text-` or `ub-text-`. An element with no `id` and no class is written as a path to the nearest of up to four ancestors that has one, as in `button.al-button > svg > path`. It writes an `id` or a class that is not a plain CSS name with the escapes that CSS writes, such as `.md\:flex`. A selector that would be over 200 characters is written with one class of each element, or none, and not cut.

That selector is short, so it often names many elements: `a.al-day__action` is every action link of the month screen. `board.js` asks the screen's document which elements the selector matches, in document order, and writes how many as `target_of` and the place of the element under the pin among them as `target_nth`. So `"target_nth":2,"target_of":10` is the second of ten. A reader of the screen's markup can count to that element.

The server shapes `target` and `target_text` and does not refuse them. It turns each run of white space into one space, drops control characters, and cuts them to their length. It refuses a `target_nth` that is not from 1 to `target_of`, a `target_of` over 100000, one of the two without the other, and either on a pin on the board or with a `target` that is `""`.

### Finding the element in the source

`unbuilt comments list` turns those four keys into the file, the line and the column of the element's start tag, so an agent opens the one element and does not search for it. The program does it with its own reader of markup, with no browser, and it reads the screen file as it is on disk, `<product>/screens/<screen>`. So it finds the element that the markup writes, and not one that a script of the page makes.

It reads the selector as a path of tags, `#id`, `.class` and `*`, joined by `>` or a space, as `board.js` writes it. It finds the elements of the screen that the selector matches, in document order, with the elements that a browser makes for markup that leaves them out: `html`, `body`, and a `tbody` in a `table`. It does not look inside a `template` or a `noscript`. Then it picks one:

| The page now | The answer |
|---|---|
| The selector matches `target_of` elements, as it did, and the `target_nth` of them has the text of `target_text`. | That element, with no note. |
| The selector matches another number of elements, so the page has changed. | The nearest element that has the text, if one is nearer than the rest and no farther from `target_nth` than the count changed by. A note says the page changed and that this may be a neighbour. |
| The element at `target_nth` does not fit, and exactly one element that the selector matches has the text. | That one, with the note `found by its text`. |
| The selector matches as many elements as it did, and the one at `target_nth` has other text, and no single other one has the text. | The one at `target_nth`, with a note that it was probably reworded. |
| None of these. | No element. The row says why. |

The text of an element is compared as a reader sees it. Only letters and digits count, in any case, and a reference that the reader does not know, such as `&copy;`, is dropped, so white space, `text-transform` and a symbol do not tell two texts apart. A `target_text` that is `""` fits every element. The text in the markup may be longer than `target_text`, which is cut, and still fit.

There is no element to name when the pin is on the board, which has no screen, or has no `target`, or when the screen file is not there, or the selector uses more than this tool reads, or the selector matches nothing, or it matches elements and none can be told as the one. The listing says which. `unbuilt comments check` does not fail on it, as [the commands](#the-commands) say.

The address `<product>/boards/<board>.html#comment-<id>` opens the board at the pin, as in `almanac/boards/month.html#comment-1`.

## The operations

Seven operations change a file. Each runs under a lock from the read of the file to its rename, and the lock also holds against an `unbuilt comments` command in another process.

| Operation | What it does | HTTP `op` | Command |
|---|---|---|---|
| Add | Adds an open comment with the next number, at the end of the file. | `add` | None. |
| Edit | Replaces the text of a comment. | `edit` | None. |
| Reply | Adds a reply. | `reply`, by `reviewer` | `reply`, by `agent` |
| Resolve | Sets the status to `resolved`. A note becomes a reply, when the status changes. | `resolve`, by `reviewer` | `resolve`, by `agent` |
| Reopen | Sets the status to `open`, in the same way. | `reopen`, by `reviewer` | `reopen`, by `agent` |
| Delete | Removes the comment and its replies. | `delete` | None. |
| Prune | Deletes every resolved comment, as if each had been deleted in turn. | None. | `prune` |

A text is trimmed before it is checked. A resolve of a resolved comment, and a reopen of an open one, change nothing and succeed. The server and the commands do not check that `flow`, `screen`, `width` and `theme` exist on the board. `unbuilt comments check` does.

## The endpoint

Only `unbuilt serve` has the endpoint. It listens on 127.0.0.1 by default and serves the design folder as static files. It answers every request with `Cache-Control: no-store`, so a reload shows what is on disk.

`unbuilt serve DIR [PORT] [--bind ADDR] [--no-reload]` exits with 2 when `DIR` is not a folder or `ADDR` is not an IP address or `localhost`, and with 1 when it cannot listen on the address and port, as when another program holds it. Otherwise it serves until you stop it. `--bind ADDR` listens on another IP address, such as `0.0.0.0` or `::1`. When `ADDR` is not a loopback address, the server relaxes its `Host` and `Origin` checks so pages opened by another host name or LAN IP can read files, save comments, select elements and follow live updates. `Content-Type`, `X-Design-Comments`, `Content-Length` and body checks still apply. With `--no-reload` it serves each file as it is, as [live updates](#live-updates) says.

### Reading

Reading needs no endpoint. A page fetches `<product>/comments/<board>.jsonl` as a static file, with the type `application/x-ndjson`. A 404 means the board has no comments. Skip a last line that holds `deleted`.

### Asking whether the server saves

`GET /__comments/` answers 200 with what the server can do. A static server answers it with 404.

```json
{"limits":{"body_bytes":16384,"comments":2000,"matches":100000,"replies":200,"target":200,"target_text":120,"text":4000},"ops":["add","edit","reply","resolve","reopen","delete"],"save":true}
```

### Writing

```
POST /__comments/<product>/<board>
```

`<product>` and `<board>` are a lowercase letter or a digit, then lowercase letters, digits and dashes, at most 64 characters. The page `<product>/boards/<board>.html` must exist. Send these headers:

| Header | Value |
|---|---|
| `Host` | The bound loopback address and port (by default `127.0.0.1:<port>`) or `localhost:<port>`, when bound to loopback. Any `Host` is accepted when bound to a non-loopback address. A browser sends it. |
| `Origin` | `http://` with the bound loopback address and port or `http://localhost:<port>`, when bound to loopback. Any or no `Origin` is accepted when bound to a non-loopback address. A browser sends it with a `POST`. |
| `Content-Type` | `application/json`, with or without a charset. |
| `X-Design-Comments` | `1` |
| `Content-Length` | The size of the body, at most 16384. A browser sends it. |

The body is one JSON object with an `op` and the fields of that operation. A field with `?` is optional.

| `op` | Fields |
|---|---|
| `add` | `flow`, `screen`, `width`, `theme`, `x`, `y`, `text`, `target?`, `target_text?`, `target_nth?`, `target_of?`. `screen`, `width` and `theme` are always present, as values or as `null`. |
| `edit` | `id`, `text` |
| `reply` | `id`, `text` |
| `resolve` | `id`, `text?` |
| `reopen` | `id`, `text?` |
| `delete` | `id` |

Any other field is refused, `by` and `at` among them. The reviewer is always the one who speaks, and the server's clock gives the time. On success the server answers 200 with every comment of the file after the change, in file order, as `{"comments":[...]}`. A file with no comment left answers `{"comments":[]}`.

From a shell, on the port that `unbuilt serve` printed:

```sh
curl -sS -X POST http://127.0.0.1:8765/__comments/almanac/month \
	-H 'Origin: http://127.0.0.1:8765' -H 'Content-Type: application/json' -H 'X-Design-Comments: 1' \
	-d '{"op":"add","flow":"month-notes","screen":"month-notes.html","width":1280,"theme":"dark","x":120,"y":340,"text":"Make the Edit link bigger"}'
```

### Live updates

Open pages show a change to the design folder. This part of the server serves the pages and does not touch the comments. `--no-reload` turns all of it off: the server then adds nothing to a page, and `/__changes` is no file, so it answers 404.

**The stream.** `GET /__changes` answers 200 with `Content-Type: text/event-stream` and keeps the connection open. Each event is an id and one line of JSON that names the paths that changed, from the design folder, with `/` between the names, in order:

```
id: 9c4e1f0a3b2d7e65.7
data: {"paths":["acme/screens/home.html","acme/tokens.css"]}
```

A file that was added, changed or removed is a changed path. One event holds every path that changed since the one before, so a build that writes a hundred files sends one event. The id is a number in hex that the server picks each time it starts, a dot, and the count of events since it started. The stream also sends `retry: 1000`, which tells a client to ask again a second after the server closes it, and a comment line, `: keep-alive`, after 15 seconds of silence. A `HEAD` answers 200 with the type and no events.

**A page that listens late.** A page starts to listen some time after the server sent it: its scripts run, and the browser gives it a lock and a connection for the stream. A change announced in between would be lost, so the server sends each page with the id of the last event before it read the page, and a stream can name an id, as `GET /__changes?since=9c4e1f0a3b2d7e65.7`. A browser that asks again for a stream that broke sends the id of the last event it had in the header `Last-Event-ID`, and the header counts over the address. A stream that names an id begins with one event that names every path that changed after it, in path order, with the id of the last event. It begins with nothing more when nothing changed. When the server cannot know what came after the id, the first event is `{"paths":[],"stale":true}`. That is so for an id of another run of the server, as one from before a restart, for an id older than the last 64 events, which are all that the server keeps, and for anything that is not an id. A stream that names no id hears only what is announced after it opens.

**How a change is found.** A thread walks the design folder about seven times a second and compares each file's path, modification time and length with the walk before. It sends an event when the folder has been still for a moment, and at least once a second while it keeps changing, so a page sees a change within about half a second. These are the limits of that:

- A name that starts with a dot is skipped, in a file or a folder, as the server serves none.
- A write that keeps a file's length and lands in the same tick of the clock as the one before is not noticed.
- A symlink to a file is watched as that file. A symlink to a folder is not entered.
- A walk records at most 5,000 files, in path order, files before folders. `unbuilt serve` says so on its error output when the folder has more, and a change to a file past the limit is not announced.

**Who may listen.** The stream has the refusals of every other address: on a loopback address, a `Host` that is not this server is 403, and a request that names another site in `Origin` is 403 too, with the sentence that a write gets, since a page of another site can ask for a stream and cannot read it, but would hold a place. A page of this server sends no `Origin` or its own. When bound to a non-loopback address, `Host` and `Origin` are not checked. A method other than `GET` or `HEAD` is always 405. A server holds at most 16 streams at once, and a client past that gets 503 with `{"error":"this server has as many pages listening for changes as it allows"}`. A stream is also a connection, so it counts in the server's limit of 64, and 48 are left for files. When a client closes its end, the server notices within a second and frees the place. When the server stops, it ends every stream.

**The script.** The server adds one `<script data-since="...">` to each HTML page it sends, before the last `</body>`, or at the end of a page that has none, with the id of the last event before it read the page. The file on disk never holds it, `unbuilt check` never sees it, and `Content-Length` counts it. A file that is not HTML, and every answer that is not a page, is sent as it is. The script is [`assets/reload.js`](../assets/reload.js). It opens the stream with the last id that the page knows, so a change made while the page loads reaches it too, and, for each event, dispatches a cancelable `unbuilt:change` event on `window`, whose `detail` is `{ paths, stale }`. If no listener calls `preventDefault()`, the page reloads when one of the paths is its own file or any file that is not a page, a `.json`, `.jsonl`, `.md`, `.toml` or `.txt` file, since a stylesheet or a font may style it. `board.js` listens and cancels the event when it has drawn the change itself, as [a board](boards.md#when-a-file-changes) does.

- **One stream for all the pages of a browser.** A browser keeps about six connections to one server, and a stream holds one for as long as its page is open, so a few pages would leave none for anything else. The pages of one browser share a stream, held by one page, which tells the others over a `BroadcastChannel`, with each event's id. The others wait on a lock, and the next one takes the stream when the page that holds it closes or reloads, and names the last id it was told. A browser without `navigator.locks` gives each page its own stream. A page that waits on the lock is told only what is announced after its script starts, so a change announced in the moment before that can stay unseen in that page until the same file changes again or the page reloads.
- **A screen on a board.** A screen that a board frames opens no stream. The board draws it again. A screen opened in a window of its own reloads itself.
- **After a break.** A stream that broke is asked for again with the id of its last event, and a stream that was refused is asked for again every 30 seconds with the last id the page knows, so the page hears what it missed. When the server has stopped and started again, or the page missed more than the server keeps, the first event says `stale: true`, and the page reloads.

### What the server refuses

An error answers `{"error":"<a sentence>"}`. The sentence never quotes a header or the body. The server makes its checks in the order of the table. It reads the body only after the check of the board, and it writes the file only after every check has passed.

| Status | When | `error` |
|---|---|---|
| 403 | `Host` is not this server, on any request when bound to loopback. | `this server answers only to 127.0.0.1 and localhost, on its own port` (with the bound loopback IP) |
| 405 | A method other than `GET` or `HEAD` on `/__comments/`, on `/__changes` or on a static file, or other than `POST` on `/__comments/<product>/<board>`. `OPTIONS` is one of them. An `Allow` header names the methods that work. | `this method is not allowed here` |
| 403 | `Origin` is missing or is not this server, when bound to loopback. | `this endpoint answers only the design's own page` |
| 415 | `Content-Type` is not `application/json`. | `the content type must be application/json` |
| 403 | `X-Design-Comments: 1` is missing. | `the header X-Design-Comments: 1 is missing` |
| 411 | The body is chunked, or there is no `Content-Length`. | `send a Content-Length and not a chunked body` |
| 400 | `Content-Length` is not a number. | `the Content-Length is not a number` |
| 413 | `Content-Length` is over 16384. The server answers without reading the body. | `the body is at most 16384 bytes` |
| 404 | The product or the board fails the name rule, has no page, or has a symlink on the way to its page or its comments. | `there is no such board` |
| 400 | The body is shorter than its `Content-Length`, is not a JSON object, does not fit its `op`, or holds a value out of range. | Such as `the body does not fit the reply operation, which takes: op, id, text` |
| 404 | The comment is not in the file. | Such as `there is no comment 99` |
| 409 | The comment file on disk is broken, so the server changes nothing. | ``the comment file on disk is broken, so nothing was changed; `unbuilt comments check` lists the problems`` |
| 500 | The file cannot be read or written. | `the comment file could not be read or written` |
| 503 | `GET /__changes` when 16 streams are open. | `this server has as many pages listening for changes as it allows` |

The address `/__selection` has its own table of refusals, in [the selected element](selection.md#what-the-server-refuses). It has the same checks of `Host` and `Origin` and a header of its own, `X-Design-Selection: 1`.

A request head over 16 KiB answers 431. The server reads one request from a connection and closes it, so a second request hidden in a body is never run. It sends no `Access-Control-Allow-` header, so a page on another site cannot pass the checks of `Origin`, `Content-Type` and `X-Design-Comments`. It serves no file whose name starts with a dot and no path that leaves the folder. It writes only the comment file of the board in the address.

A browser asks for `/favicon.ico` by itself. When the folder has no such file at its root, the server answers 204 with no body instead of 404, so a page logs no error for it.

## What a board shows

`board.js` draws the comments of a board. It asks `GET /__comments/` once when the board opens.

- **Comment mode.** The **Comment** button or `C` turns it on. The pointer is a cross, and the board outlines the element under it in blue, so that you see which element a click will name before you click. The outline is a box of the board's, over the surface. It does not touch the screen's page, and leaving comment mode leaves nothing in it. It is the same element that the click records as the target. A click on a screen opens a form at that point, and a click on a state outside its frames opens one for a pin on the board. Cmd or Ctrl with Enter saves, and Esc drops the form. A write that fails shows the server's sentence under the field and keeps the text.
- **Pins.** A pin is a numbered marker at its point, the same size at every zoom. An open pin and a resolved pin have different colors. A pin shows with its frame, so the Theme switch hides the pins of the other theme. A comment whose state, screen, width or theme is no longer on the board has no pin. Its entry says `Lost its place`, with the reason.
- **The list of comments.** It is at the right of the board, under the toolbar. Its head shows the number of open comments. **Open**, **Resolved** and **All** filter it. An entry shows the state, the frame, the text, the target, the time and the replies. Its actions are **Reply**, **Resolve** or **Reopen**, **Edit**, **Delete** and **Copy link**.
- **Opening one.** A click on an entry flies to its pin, and switches the theme when the pin is on a frame of the other theme. The address then ends in `#comment-<id>`, and a board opened at that address opens the comment.
- **Fresh.** The board reads the file again when the file changes on disk, as when an agent runs `unbuilt comments resolve`, and when its window gets the focus back. The pins and the list change in place, and the view stays where it is. A form that is open is not touched: its text, its entry and its pin stay as they are, and the list catches up when the form is saved or closed. A server run with `--no-reload` sends no change, so only the focus reads the file again.

When the answer to `GET /__comments/` is not `{"save": true, ...}`, the board is read-only. The **Comment** button is off, an entry has only **Copy link**, and the list says ``These comments are read-only here. Run `unbuilt serve` on this folder to add or change them.`` A static server that serves the comment files still shows the pins and the entries. A read-only board does not select an element either, as [the selected element](selection.md#what-a-board-does) says. A board opened from disk shows no comments, because the browser does not let the page read the file.

The board saves comments only when the folder is served so that its address ends in `<product>/boards/<board>.html`, and `/__comments/` is at the root of the server. `unbuilt serve DIR` serves the design folder at its root.

## The commands

The commands take the design folder `DIR`, and `PRODUCT` and `BOARD` are names as in the address of a board. Paths in their output are from the folder you run them in.

| Command | What it does |
|---|---|
| `unbuilt comments list DIR [--all] [--board NAME] [--json]` | Prints every open comment of every board, with what an agent needs to act on it. `--all` adds the resolved ones. `--board NAME` keeps one board. `--json` prints the comments as a JSON list, each with its `product`, `board`, `link` and `source` before the keys of the file. `source` is `null` for a pin on the board, `{"file", "line", "column", "how", "note"}` for an element found, and `{"error"}` for one that was not. `how` is `at_its_place`, `shifted`, `by_text` or `reworded`. |
| `unbuilt comments reply DIR PRODUCT BOARD ID TEXT` | Adds a reply by `agent`. Write `--` before a `TEXT` that starts with a dash. |
| `unbuilt comments resolve DIR PRODUCT BOARD ID [--note TEXT]` | Marks the comment resolved. The note becomes a reply by `agent`. |
| `unbuilt comments reopen DIR PRODUCT BOARD ID [--note TEXT]` | Marks the comment open. The note becomes a reply by `agent`. |
| `unbuilt comments prune DIR [--board NAME] [--dry-run]` | Removes every resolved comment, with its replies, from every comment file. `--board NAME` prunes one board only. `--dry-run` says what it would remove and writes nothing. See [pruning](#pruning-resolved-comments). |
| `unbuilt comments check DIR` | Prints a problem for each line that is not a comment, each number used twice, each file of a board that does not exist, and each comment whose `flow`, `screen`, `width` or `theme` its board does not have. It prints a warning, and does not fail, for each open comment whose element is no longer in its screen. |

`list` prints each comment like this:

```
almanac/month  comment 1  open
  place:       almanac/boards/month.html#comment-1
  board file:  almanac/boards/month.html
  flow:        month-notes
  screen file: almanac/screens/month-notes.html
  frame:       1280 px wide, dark theme
  point:       x 120, y 340, inside the screen, in its own CSS pixels
  target:      a.al-day__action
  target text: Edit
  element at:  almanac/screens/month-notes.html:40:27
  written:     2026-12-03T18:04:45Z
  comment:
    Make the Edit link bigger
```

`element at` is the screen file with the line and the column of the start tag of the element under the pin, in the form that an editor or a terminal opens, as `almanac/screens/month-notes.html:40:27`. A pin on the board has no such row. When the program cannot name the element, the row says `not found:` and why, and the command still exits with 0. When the answer is not sure, a line under the row says why. After a row was added above the element, for example:

```
  element at:  almanac/screens/month-notes.html:39:27
               the page has changed since the pin was dropped: the target matched 10 elements then and matches 11 now, and this is the element with the recorded text that is nearest to the recorded place, so it may be a neighbour of the one the pin was on
```

[Finding the element in the source](#finding-the-element-in-the-source) says how the program picks it.

A first line counts the comments, and two last lines show the commands that answer one. With no open comment, `list` prints `No open comments (in DIR).`, and how many are resolved when there are some.

`check` prints each problem as `FILE:LINE: [comment] MESSAGE` and a count, or a line that starts with `ok:`:

```
almanac/comments/month.jsonl:3: [comment] flow nope is not a state of this board (its states: month-notes, month-empty, day-open)
```

A warning is the same line with `warning:` after the tag. A pin points at an element, and pages change after a comment is made, so an element that is gone is not a mistake of the file. The command exits with 0, and its `ok:` line ends with the number of warnings:

```
almanac/comments/month.jsonl:3: [comment] warning: the element this pin was on cannot be found in its screen: no element of the screen matches the target any more
ok: 3 comments in 1 files in ., 1 warning
```

A resolved comment gets no warning, as the change that answered it may be what moved the element. A comment that names an element with a note, as above, gets none either, and a pin on the board, or one with no `target`, names none to lose.

A change prints one line, such as `Resolved comment 1 on almanac/month.`. A resolve of a resolved comment prints ``Nothing changed: comment 1 on almanac/month is already resolved. Use `reply` to add to it.``

### Pruning resolved comments

A resolved comment stays in its file until someone removes it. Its answer is already in git, in the commit that resolved it. So prune the resolved comments from time to time, in a commit after the one that answered them. `git log -p -- almanac/comments/month.jsonl` still shows each comment and its answer.

`prune` deletes every resolved comment of every comment file under `DIR`. An open comment keeps its line, byte for byte. A prune works as a [delete](#the-operations) of each resolved comment. The comments stay in the order of their `id`. When the largest number of a file was resolved, the file keeps it on the `{"deleted":N}` line, as [after a delete](#the-deleted-number). When no comment is left in a file, the file is removed, and its numbers start again at 1. The `comments` folder goes too, when nothing else is in it.

`prune` reads every file before it writes one. A file that is broken, or whose board has no page, stops the run. The command prints each problem as `check` does, writes nothing, and exits with 1. `--board NAME` selects boards as `list` does, so a broken file of another board does not stop it.

It prints one line for each file it changed, in path order, then a total. The total counts every comment that stays in the files it looked at.

```
Removed 2 resolved comments from almanac/month. 1 comment stays.
Removed 2 resolved comments from 1 file. 1 comment stays.
```

With `--dry-run`, each line says `Would remove` and the last one ends with `Nothing was written.` When no comment is resolved, `prune` prints `Nothing to remove: no resolved comment (in DIR).` and exits with 0, so a second run changes nothing.

| Exit code | When |
|---|---|
| 0 | Success, or no problem found. |
| 1 | A request is refused, a comment file is broken, or `check` finds a problem. The command prints `error:` and the reason, and changes nothing. |
| 2 | `DIR` is not a folder, or the command line is not understood. |
