# Tutorial: draw your first design

In this tutorial you start the design of a product named Acme, with the class prefix `ac-`. You change a color and watch every screen follow it, break a rule and let the check find it, and draw a component and a screen of your own. Then you put the screen on a board, leave a review comment on it, and answer the comment in git. It takes about 30 minutes.

You need Rust 1.89 or later, git, a terminal and a browser. Every command after step 2 runs in the folder `acme/design`.

## 1. Install unbuilt

Install release 0.5.1 of unbuilt, and print its version:

```sh
cargo install --git https://github.com/khamutov/unbuilt --tag v0.5.1 --locked
unbuilt --version
```

The last line of the output is:

```
unbuilt 0.5.1
```

## 2. Start the design

Make a git repository for the product, and start its design folder:

```sh
mkdir acme
cd acme
git init
unbuilt init design acme
```

`unbuilt init` prints a line for each file it writes, and one line at the end:

```
wrote    design/acme/acme.tokens.json
wrote    design/acme/components/base.css
wrote    design/acme/components/button.css
...
wrote    design/acme/board.js
wrote    design/unbuilt.toml
Started the product acme. Its pages still draw the example's calendar screens, and you replace them with yours. Run `unbuilt serve design` to see them, and `unbuilt guide` to read the method.
```

Go to the design folder, run the check, and commit the start:

```sh
cd design
unbuilt check .
git add -A
git commit -m "Start the acme design"
```

The check prints:

```
ok: 12 pages and 10 stylesheets in .
```

## 3. Look at what you got

Open a second terminal, go to `acme/design`, and serve the folder:

```sh
unbuilt serve .
```

It prints the address, and serves until you stop it:

```
http://127.0.0.1:8765/acme/
```

Leave it running for the rest of the tutorial. Open the address in your browser. This is the index of your product, and it links every layer of the design:

- **Raw tokens** and **Semantic tokens** draw the colors, sizes and text styles of `acme/acme.tokens.json`. Everything else takes its values from them.
- **Components** lists one page for each component. Open **Button**. The page draws every state of the button, such as hover and disabled.
- **Screens** lists the boards. Open **Month**. A board lays out screens, which are whole windows of the app, at a wide window and at a phone.

Pick **Light** and then **Dark** in the **Theme** switch at the top of the board. Every frame follows.

The screens draw a calendar app. `unbuilt init` copies them from the example that ships in the binary, and you replace them with Acme's own screens over time.

## 4. Make the index yours

The index still says that Acme is a made-up app. Open `acme/index.html`, and replace the paragraph under `<h1>`, the one that starts with `<p class="lede">`, with this line:

```html
<p class="lede">The design of Acme, kept in git beside its code. The calendar screens came with unbuilt init, and Acme's own screens take their place one at a time.</p>
```

Look at the index in the browser. It shows your text. `unbuilt serve` watches the folder, and a page that is open draws a change without a reload.

## 5. Change a token

The filled button and the bar beside today's row take their color from the semantic token `semantic.border.line`. Open `acme/acme.tokens.json`, and find its line:

```json
      "line": {"$value": "{raw.color.blue.600}", "$extensions": {"mode": {"dark": "{raw.color.blue.300}"}}}
```

Point it at the green of the palette, in both themes:

```json
      "line": {"$value": "{raw.color.green.600}", "$extensions": {"mode": {"dark": "{raw.color.green.300}"}}}
```

Write the CSS again from the source:

```sh
unbuilt generate .
```

`generate` prints `wrote` before each file it changed and `current` before each file that was already right:

```
wrote    acme/tokens.css
wrote    acme/themes.css
wrote    acme/raw.html
wrote    acme/semantic.html
current  acme/site.css
current  acme/board.css
current  acme/board.js
current  acme/boards/day.html
current  acme/boards/month.html
current  acme/components/button.html
current  acme/components/day-row.html
current  acme/components/note-field.html
current  acme/components/top-bar.html
current  acme/index.html
```

On the Month board, go to the state **A new month, no notes yet**. The button **Write today's note** and the bar beside day 1 are green in every frame. Switch the theme. They are green in the dark theme too, in a lighter green. The screens name `var(--border-line)` and never a color, so one line of the source changes all of them. [The token source](tokens.md) describes every type and rule of the source.

## 6. Break a rule

Open `acme/components/button.css`. The first rule, `.ac-button`, holds this line:

```css
  color: var(--bg-surface);
```

Change it to a color of its own:

```css
  color: white;
```

Open the screen at `http://127.0.0.1:8765/acme/screens/month-empty.html#pin-dark`. The label of the button **Write today's note** is white on light green, and it is hard to read. `white` is one color in both themes, and `--bg-surface` has a dark value of its own.

Run the check:

```sh
unbuilt check .
```

It prints one line for each problem, and a count, and exits with 1:

```
acme/components/button.css:9: [literal] color: white is a color of its own, and every color is a token
1 problem(s) in .
```

The line names the file, the line number, the rule in brackets, and what is wrong. Change line 9 back:

```css
  color: var(--bg-surface);
```

Run the check again:

```sh
unbuilt check .
```

```
ok: 12 pages and 10 stylesheets in .
```

A person or a coding agent can make this mistake on any page. The check finds it before a reviewer has to. [The check](check.md) lists every rule.

## 7. Add a component

Acme needs a banner, a line at the top of a page that says how the month stands. It has two states, done and late.

Write its stylesheet, `acme/components/banner.css`. Every class starts with `ac-`, and every color is a token:

```css
.ac-banner {
  padding: 12px 16px;
  background: var(--bg-surface);
  border: 1px solid var(--border-default);
  border-left: 4px solid var(--status-done);
  border-radius: var(--card-radius);
}

.ac-banner--late {
  border-left-color: var(--status-late);
}
```

Write its page, `acme/components/banner.html`. It draws each state in a figure of its own. The two comments `chrome:begin` and `chrome:end` mark where `generate` writes the header:

```html
<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Banner - Acme design</title>
<link rel="stylesheet" href="../tokens.css">
<link rel="stylesheet" href="../themes.css">
<link rel="stylesheet" href="../site.css">
<link rel="stylesheet" href="base.css">
<link rel="stylesheet" href="banner.css">
</head>
<body class="ub-text-body-m">
<!-- chrome:begin --><!-- chrome:end -->
<main>
<h1 class="ub-text-title-l">Banner</h1>
<p class="lede">One line at the top of a page that says how the month stands.</p>
<div class="spec-grid">

<figure class="spec-cell">
<div class="spec-stage ac-app text-body-m">
<p class="ac-banner text-body-m">Every note of the month is written.</p>
</div>
<figcaption class="spec-caption ub-text-body-s"><span class="spec-caption__name ub-text-label-m">Done.</span> A green edge.</figcaption>
</figure>

<figure class="spec-cell">
<div class="spec-stage ac-app text-body-m">
<p class="ac-banner ac-banner--late text-body-m">Two notes are late.</p>
</div>
<figcaption class="spec-caption ub-text-body-s"><span class="spec-caption__name ub-text-label-m">Late.</span> A rust edge.</figcaption>
</figure>

</div>
</main>
</body>
</html>
```

Write the header, then run the check:

```sh
unbuilt generate .
unbuilt check .
```

`generate` prints `wrote    acme/components/banner.html` among the `current` lines. The check finds one problem:

```
acme/components/banner.html:1: [index] this component page is not listed in the Components section of the index
1 problem(s) in .
```

A reviewer finds a component through the index, so the check wants every component page listed there. Open `acme/index.html`. In `<section id="components">`, add this line after the line of Top bar:

```html
<li><a class="ub-text-title-s" href="components/banner.html">Banner</a><span class="ub-text-body-s">One line that says how the month stands, done or late.</span></li>
```

Run the check again:

```sh
unbuilt check .
```

```
ok: 13 pages and 11 stylesheets in .
```

Open the index, and then **Banner**. The page draws both states side by side. Switch the theme to see them dark.

## 8. Draw a screen

A screen is one window of the app. Write `acme/screens/review.html`, a summary of March that shows the late banner:

```html
<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>March in review | Acme</title>
<link rel="stylesheet" href="../tokens.css">
<link rel="stylesheet" href="../themes.css">
<link rel="stylesheet" href="../components/base.css">
<link rel="stylesheet" href="../components/banner.css">
<link rel="stylesheet" href="screen.css">
</head>
<body class="ac-app ac-screen text-body-m">
<span id="pin-light"></span><span id="pin-dark"></span>
<main class="ac-page">
<div class="ac-pagehead">
<h1 class="text-title-l">March in review</h1>
<p class="ac-pagehead__line text-body-m">7 notes in 10 days.</p>
</div>
<p class="ac-banner ac-banner--late text-body-m">Two notes are late.</p>
<p class="ac-more text-body-m"><a href="month-notes.html">Back to the month</a></p>
</main>
</body>
</html>
```

The banner's markup is the same as on its component page. The two empty `span` elements let a board pin the screen to the light or the dark theme.

Run the check:

```sh
unbuilt check .
```

```
acme/screens/review.html:1: [board] this screen is shown by no frame on a board
1 problem(s) in .
```

A screen that no board shows is a screen that nobody reviews, so the check wants it on a board.

## 9. Put the screen on a board

Write the board `acme/boards/review.html`. It has one state, and the state has two frames, a wide window 1280 pixels wide and a phone 392 pixels wide. Each frame shows the screen twice, once pinned to each theme, and the **Theme** switch shows one of the two:

```html
<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Review - Acme design</title>
<link rel="stylesheet" href="../tokens.css">
<link rel="stylesheet" href="../themes.css">
<link rel="stylesheet" href="../site.css">
<link rel="stylesheet" href="../board.css">
</head>
<body class="board-page ub-text-body-m">
<!-- chrome:begin --><!-- chrome:end -->
<main class="board">
<div class="board-canvas">
<div class="board-intro">
<h1 class="ub-text-title-l">Review</h1>
<p class="lede">How a month stands, drawn at a wide window, 1280 pixels, and at a phone, 392.</p>
</div>
<section class="board-flow" id="review-late" aria-labelledby="review-late-title">
<div class="board-flow__head">
<h2 class="ub-text-title-m" id="review-late-title">A month with late notes</h2>
<p class="board-flow__note ub-text-body-s">Two notes of March are late, and the banner says so.</p>
</div>
<div class="board-flow__frames">
<figure class="board-frame">
<figcaption class="board-frame__caption ub-text-body-s">
<span><span class="board-frame__name ub-text-label-m">Wide</span><span class="board-frame__size ub-text-mono-s">1280 x 280</span></span>
<a class="board-frame__open ub-text-label-m" data-pin="light" href="../screens/review.html#pin-light">Open full window</a>
<a class="board-frame__open ub-text-label-m" data-pin="dark" href="../screens/review.html#pin-dark">Open full window</a>
</figcaption>
<div class="board-frame__stage">
<iframe class="board-frame__screen" data-pin="light" src="../screens/review.html#pin-light" title="A month with late notes, wide, light" width="1280" height="280" loading="lazy"></iframe>
<iframe class="board-frame__screen" data-pin="dark" src="../screens/review.html#pin-dark" title="A month with late notes, wide, dark" width="1280" height="280" loading="lazy"></iframe>
</div>
</figure>
<figure class="board-frame">
<figcaption class="board-frame__caption ub-text-body-s">
<span><span class="board-frame__name ub-text-label-m">Phone</span><span class="board-frame__size ub-text-mono-s">392 x 260</span></span>
<a class="board-frame__open ub-text-label-m" data-pin="light" href="../screens/review.html#pin-light">Open full window</a>
<a class="board-frame__open ub-text-label-m" data-pin="dark" href="../screens/review.html#pin-dark">Open full window</a>
</figcaption>
<div class="board-frame__stage">
<iframe class="board-frame__screen" data-pin="light" src="../screens/review.html#pin-light" title="A month with late notes, phone, light" width="392" height="260" loading="lazy"></iframe>
<iframe class="board-frame__screen" data-pin="dark" src="../screens/review.html#pin-dark" title="A month with late notes, phone, dark" width="392" height="260" loading="lazy"></iframe>
</div>
</figure>
</div>
</section>
</div>
</main>
<script src="../board.js"></script>
</body>
</html>
```

The `width` and the `height` of an iframe are the size of the window that its frame stands for, and the `height` is also the least height of the frame. This screen is short, so 280 and 260 hold all of it. A real screen is often taller than its window. Under `unbuilt serve`, the board then makes the frame as tall as the page, so you write the height of the window, such as 800 for a desktop window, and measure nothing. [The height of a frame](boards.md#the-height-of-a-frame) says how.

Open `acme/index.html`. In `<section id="screens">`, add this line after the line of Day:

```html
<li><a class="ub-text-title-s" href="boards/review.html">Review</a><span class="ub-text-body-s">How a month stands.</span></li>
```

Write the headers, then run the check:

```sh
unbuilt generate .
unbuilt check .
```

The header of every board lists the boards, so `generate` writes all three:

```
current  acme/tokens.css
current  acme/themes.css
current  acme/raw.html
current  acme/semantic.html
current  acme/site.css
current  acme/board.css
current  acme/board.js
wrote    acme/boards/day.html
wrote    acme/boards/month.html
wrote    acme/boards/review.html
current  acme/components/banner.html
current  acme/components/button.html
current  acme/components/day-row.html
current  acme/components/note-field.html
current  acme/components/top-bar.html
current  acme/index.html
ok: 15 pages and 11 stylesheets in .
```

Open the index, and then **Review**. The board shows your screen at both widths. Each frame is the screen's own page in a window of that width, so the phone frame lays the screen out as a phone would. Switch the theme, and both frames follow.

Commit the work:

```sh
git add -A
git commit -m "Draw the review screen"
```

## 10. Leave a review comment

Now be the reviewer. On the Review board, pick **Light** in the **Theme** switch. Click **Comment** in the toolbar at the top right of the board, and move the pointer over the Wide frame. A blue outline follows the pointer and shows the element a click will name. Click the banner **Two notes are late.** A form opens at the point. Type:

```
Say which days are late.
```

Press Cmd and Enter, or Ctrl and Enter. A numbered pin marks the point, and the list of comments at the right shows the comment.

`unbuilt serve` saved it as a line of `acme/comments/review.jsonl`. List the open comments in the terminal:

```sh
unbuilt comments list .
```

```
1 open comment on 1 board. Paths are from the folder you run this in.

acme/review  comment 1  open
  place:       acme/boards/review.html#comment-1
  board file:  acme/boards/review.html
  flow:        review-late
  screen file: acme/screens/review.html
  frame:       1280 px wide, light theme
  point:       x 640, y 138, inside the screen, in its own CSS pixels
  target:      p.ac-banner.ac-banner--late
  target text: Two notes are late.
  element at:  acme/screens/review.html:20:1
  written:     2026-12-03T20:01:45Z
  comment:
    Say which days are late.

Answer one:  /Users/you/.cargo/bin/unbuilt comments reply . PRODUCT BOARD ID TEXT
Close one:   /Users/you/.cargo/bin/unbuilt comments resolve . PRODUCT BOARD ID --note TEXT
```

Your point, time and path differ. `target` and `target text` name the element under the pin, and `element at` is its line in the screen file, so you find it without the browser.

## 11. Answer the comment

Open `acme/screens/review.html`, and change the banner's text:

```html
<p class="ac-banner ac-banner--late text-body-m">Two notes are late, on the 4th and the 8th.</p>
```

Run the check, then resolve the comment with a note that says what changed:

```sh
unbuilt check .
unbuilt comments resolve . acme review 1 --note "The banner names the late days."
```

```
ok: 15 pages and 11 stylesheets in .
Resolved comment 1 on acme/review.
```

Look at the board. The pin of comment 1 takes the color of a resolved comment, and the comment shows your note as a reply. The command writes the reply as by `agent`, because the terminal side of the comments is the side a coding agent uses.

Commit the comment file with the change that answers it:

```sh
git add -A
git commit -m "Name the late days in the review banner"
```

The comment, the change and the answer are now one commit. A reviewer who reads the history sees why the banner changed.

## 12. Prune the resolved comment

A resolved comment stays in its file until you remove it. See what a prune would remove, then prune:

```sh
unbuilt comments prune . --dry-run
unbuilt comments prune .
```

```
Would remove 1 resolved comment from acme/review. None would stay, so the file would be removed.
Would remove 1 resolved comment from 1 file. None would stay. Nothing was written.
Removed 1 resolved comment from acme/review. None stay, so the file is removed.
Removed 1 resolved comment from 1 file. None stay.
```

Commit the prune on its own:

```sh
git add -A
git commit -m "Prune the resolved comments"
```

The comment is gone from the folder and stays in the history. This command shows it with its answer:

```sh
git log -p -- acme/comments/review.jsonl
```

## 13. Hand the CSS to the app

The app loads the same custom properties as the screens. Open `unbuilt.toml`:

```toml
unbuilt = "0.5.1"
# Text that no page or stylesheet may hold, such as the path of the app.
forbid = []

[product.acme]
prefix = "ac-"
```

The first line pins the release that draws the folder, so every contributor runs 0.5.1. Replace the file with this text. It forbids any page to reach into the app at `../app`, and it asks for a copy of `tokens.css` inside the app:

```toml
unbuilt = "0.5.1"
# Text that no page or stylesheet may hold, such as the path of the app.
forbid = ["../app"]

[product.acme]
prefix = "ac-"

[product.acme.copies]
css = ["../app/src/tokens.css"]
```

Write the copy and run the check:

```sh
unbuilt generate .
unbuilt check .
```

`generate` prints `wrote    ../app/src/tokens.css` among the `current` lines, and makes the folders on its way. The check prints `ok:`. The app now loads the same tokens as the design, and `unbuilt generate . --check` fails when the copy is edited or gone.

Commit the result:

```sh
git add -A
git commit -m "Copy the tokens into the app"
```

Stop the server with Ctrl+C in its terminal.

## Where to go next

You have a design folder with a token change, a component, a screen and a board of your own, and a review comment answered in git.

- **Work with a coding agent.** `unbuilt guide` prints the method for an agent, from the binary you installed. Add this line to the `AGENTS.md` of your repository:

	```
	Before you work in the design folder, run `unbuilt guide` and follow it.
	```

- **Pin the release for the whole project.** `unbuilt.toml` names 0.5.1, and `check` and `generate` refuse to run as another release. To give the repository its own copy of that release, see [Install](../README.md#install).
- **Replace the calendar.** Delete each example page that Acme does not need, and remove its link from the index. Run `unbuilt generate .` and then `unbuilt check .`, which lists each page that still points at a deleted one.
- **Read the reference.** [The design folder](design-folder.md), [the token source](tokens.md), [the check](check.md), [screens and boards](boards.md) and [review comments](comments.md) describe each part in full. [The how-to guides](how-to.md) are the recipes for the tasks you did here.
