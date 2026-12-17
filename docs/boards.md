# Screens and boards

A screen is one state of a window of the app, drawn as a page of its own in `<product>/screens/`. A board is a page in `<product>/boards/` that lays the screens of one flow out as frames, side by side, at the widths of the windows they stand for. The example board is [`examples/almanac/boards/month.html`](../examples/almanac/boards/month.html).

## What a screen page holds

A screen looks like the app and nothing else. The rule [`screen`](check.md#screen) holds these points:

- It has no header, so it holds no chrome markers.
- It links `../tokens.css`, `../themes.css`, and stylesheets in `components/` and `screens/`. It does not link `site.css` or `board.css`, so the rule [`class`](check.md#class) keeps the classes `site-`, `spec-` and `board-` out of it.
- It holds an element with the id `pin-light` and one with the id `pin-dark`. An address that ends in `#pin-dark` draws the page dark, as [the theme switch](#the-theme-and-zoom-switches) describes.
- A link leads to another screen, so a person clicks through a flow. A link to a screen that is not drawn, or to a place outside the design, is `href="#"` with a `title` that says why.

The example adds conventions that the check does not hold. The body is `<body class="al-app al-screen text-body-m">`, where `al-app` holds the app's reset and is the container that every component's breakpoints measure, so the window's width is the screen's width. The `<title>` is the one the app sets. The markup is copied from the component pages, and `screens/screen.css` holds what a screen has that no component has.

```html
<body class="al-app al-screen text-body-m">
<span id="pin-light"></span><span id="pin-dark"></span>
<header class="al-topbar">
```

## The markup of a board

A board links `../tokens.css`, `../themes.css`, `../site.css` and `../board.css`, holds the chrome markers, and loads `../board.js` before `</body>`. This is one state of the example, with one frame:

```html
<body class="board-page ub-text-body-m">
<!-- chrome:begin --> ... <!-- chrome:end -->
<main class="board">
<div class="board-canvas">
<section class="board-flow" id="month-notes" aria-labelledby="month-notes-title">
<div class="board-flow__head">
<h2 class="ub-text-title-m" id="month-notes-title">A month with notes</h2>
<p class="board-flow__note ub-text-body-s">Seven of the first ten days of March have a note, and two are late. Today has none yet, and the two days after it are not due. Only the Edit on the first day leads on, to the open day.</p>
</div>
<div class="board-flow__frames">
<figure class="board-frame">
<figcaption class="board-frame__caption ub-text-body-s">
<span><span class="board-frame__name ub-text-label-m">Wide</span><span class="board-frame__size ub-text-mono-s">1280 x 950</span></span>
<a class="board-frame__open ub-text-label-m" data-pin="light" href="../screens/month-notes.html#pin-light">Open full window</a>
<a class="board-frame__open ub-text-label-m" data-pin="dark" href="../screens/month-notes.html#pin-dark">Open full window</a>
<span class="board-frame__says">The list is one column, a day to a row, under the top bar.</span>
</figcaption>
<div class="board-frame__stage">
<iframe class="board-frame__screen" data-pin="light" src="../screens/month-notes.html#pin-light" title="A month with notes, wide, light" width="1280" height="950" loading="lazy"></iframe>
<iframe class="board-frame__screen" data-pin="dark" src="../screens/month-notes.html#pin-dark" title="A month with notes, wide, dark" width="1280" height="950" loading="lazy"></iframe>
</div>
</figure>
</div>
</section>
</div>
</main>
<script src="../board.js"></script>
</body>
```

| Part | What reads it |
|---|---|
| `.board`, and one `.board-canvas` in it | The check, and `board.js`, which moves and scales the canvas. `board.css` lays the states of the board out in it, as [the layout of a board](#the-layout-of-a-board) says. |
| `section.board-flow` with an `id` | A state of the flow. The check wants a unique `id`. `board.js` flies to it from the address, and a comment names it. |
| The first `h1` of the page | The name of the board in the list of boards. A board with no `h1` is named by its file. See [moving between boards](#moving-between-boards). |
| The `h2` of a state | The check wants text in it. The list of screens shows it. |
| `figure.board-frame` | One frame. Its `.board-frame__name` and `.board-frame__size` name it in the list of screens. With `board.js`, the size shows the size the frame has now. |
| `.board-frame__open` with `data-pin` | A link that opens the screen full-window, in the theme the board shows. |
| `.board-frame__stage` | The box that holds the two iframes. A pin on a screen is measured from its corner. |
| `iframe` with `data-pin`, `src`, `title`, `width` and `height` | The check holds it to [the rule `frame`](check.md#frame). The `width` is the width of the window, and the `height` is the height of the window and the least height of the frame, as [the height of a frame](#the-height-of-a-frame) says. The comment check matches a comment's frame by `src`, `width` and `data-pin`. |

A board is listed in the `<section id="screens">` of the product's index, and every screen is shown by a frame on some board. See [the rule `board`](check.md#board).

## The layout of a board

The states of a board read like the words of a text: left to right, and onto the next line when a line is full. A whole board comes out about as wide as it is tall, as a window is, so **Fit** shows every state as large as the window allows, and a person reads the states across and then down. This is CSS in `board.css`, so a board without `board.js` has it too.

- **A state.** A `section.board-flow` is as wide as its frames. Inside it nothing changes: the head with its `h2` and its note on top, and the frames side by side under it. The note is no wider than a line of text can be read, whatever the width of the frames.
- **The grid.** The canvas is a grid. The states fill it in the order of the page, and each starts at the top of its line. A line is as tall as its tallest state, and a column is as wide as its widest.
- **The columns.** There are as many as the least number N whose square is at least twice the number of states, and never more than the number of states. A board of 1 state has 1 column, 2 states have 2, 3 to 4 have 3, 5 to 8 have 4, 9 to 12 have 5, 13 to 18 have 6, and so on up to 12 columns at 61 states, and a board of more states stays at 12. Twice, because a state is mostly one frame that is taller than it is wide, and a window is wider than it is tall: a board of the least N whose square holds the states comes out taller than the window, and **Fit** uses only the middle of its width. A script counts nothing: CSS counts the states with selectors that read how many `.board-flow` elements the canvas holds. A title or a lede in the canvas is not counted.
- **`data-columns`.** An author sets the number with `data-columns="N"` on `.board-canvas`, a whole number from 1 to 64. `1` is a tower, one state under another. A number as large as the count of states puts every state in one line. The rule [`board`](check.md#board) refuses any other value, as the stylesheet has a rule for each of those numbers and no other.
- **What is not a state.** Anything in the canvas that is not a `section.board-flow`, such as the `h1` and the lede in `.board-intro`, takes a line of its own across every column, and is no wider than a line of text can be read.
- **The gaps.** The space between columns and between lines is 144 pixels, which is more than four times the 32 pixels between the frames of one state and nine times the 16 pixels between a head and its frames. So the frames of one state read as a group, and a head is under the frames of its own line and not of the line above.

```html
<div class="board-canvas" data-columns="3">
```

The default is for states that are one frame each, taller than they are wide. Set `data-columns` for a board of other shapes, such as states that are wide rows of frames, which want fewer columns, or a tower for a reader who wants one state under another.

## Why a frame is an iframe drawn twice

A frame could hold a copy of the screen's markup. It holds an iframe of the screen's own page instead, so the screen has one source, and a change to the screen reaches every board that shows it. The iframe is also a real window of its `width`. Container queries, line wraps and scrollbars come out as they would in an app of that width, at any zoom of the board.

The Theme switch in the header cannot reach into an iframe, which is another document. So a frame is drawn twice, one iframe pinned to each theme by the end of its address, `#pin-light` or `#pin-dark`. `themes.css` reads the pin with `:target` on the screen's pin element, so the screen draws that theme whatever the viewer's system is. The board marks each iframe with `data-pin`, and `themes.css` hides the iframes of the theme that is not in force. The cost is a second document for each frame. The example sets `loading="lazy"`, which lets a browser put off an iframe that is hidden.

A screen that is taller than its window would scroll inside its frame, and a scrollbar takes width from the window and can change how lines wrap. So with `board.js` a frame grows to the height of its page, and an author writes the height of the window, such as 800 for a desktop window, and does not measure the screen. See [the height of a frame](#the-height-of-a-frame).

## The theme and zoom switches

The header of every page that is not a screen has a Theme switch with three options, System, Light and Dark. They are radio buttons with the ids `theme-system`, `theme-light` and `theme-dark`, and CSS reads them, so the switch needs no script. System follows the viewer's setting. The choice does not carry over to another page.

| Way to pin a theme | Where it works |
|---|---|
| The Theme switch | The whole page, and on a board, which iframe of each frame shows. |
| `data-theme="light"` or `data-theme="dark"` on an element | That element and its children. |
| An address that ends in `#pin-light` or `#pin-dark` | A page that holds an element with that id, such as a screen. |

The header of a board also has a Zoom switch with two options, 50% and 100%, with the ids `zoom-50` and `zoom-100`. 50% is checked when the page opens. Without `board.js`, the switch sets the CSS `zoom` of each `.board-frame__stage`. The screen inside keeps its window, so only the drawing is smaller, and the captions keep their size. With `board.js`, the switch sets the zoom of the whole canvas.

## Moving between boards

A product with two boards or more lists its boards in the header of each board, so a person goes from one board to another without leaving the canvas. `unbuilt generate --chrome` writes the list after the header, as plain links:

```html
<nav class="board-boards ub-text-label-m" aria-label="Boards"><a href="month.html" aria-current="page">Month</a><a href="day.html">Day</a></nav>
```

The list is part of the header, so it sits between the chrome markers and `generate --check` finds a board stale when a board is added, removed or renamed. A product with one board has no list. Only a page directly in `boards/` has one.

- **The name.** A board is named by the text of its first `h1`, with its entities read and its white space collapsed. A board with no `h1`, or an empty one, is named by its file name without `.html`.
- **The order.** The boards come in the order in which the product's `index.html` first links to each one. A board that the index does not link to follows, by file name. With no `index.html`, all the boards are by file name. The rule [`index`](check.md#index) still wants every board linked.
- **The current board.** Its link has `aria-current="page"`.
- **The theme.** With the script, the theme a person picks on a board goes with them to the next board. The picker's links name it in their address, as in `day.html#theme-dark`, and a board opened at such an address starts in that theme. `board.js` keeps no store. The zoom and the place on the canvas start again on each board.
- **Without the script.** The list is a quiet row of links under the header. It works from a file, too.
- **With the script.** `board.js` takes the list out of the page and puts a picker at the top of the list of screens: a button with the name of this board. A click on it, or Enter, opens the links to every board under it, and a second click or Esc closes it. The current board is marked, and a click on it only closes the list. A choice is an ordinary navigation to the board's page, so Back returns. The arrow keys move between the links, and a click elsewhere or Tab out of the list closes it. The picker is hidden while the list of screens is closed. The list of screens comes before the canvas in the page, so Tab reaches the picker before the frames.

The Theme and the Zoom choice do not carry over to the other board. Each board opens with the System theme and fitted to the window.

## What board.js adds

`board.js` is the one script of the design. It has no dependency and keeps nothing between visits except what the address holds. It reaches only the server that served the page, for the comments of the board and for the [selected element](selection.md), and it listens for the changes that `unbuilt serve` announces.

### A canvas

The script makes `.board` a window and `.board-canvas` one surface in it, which a transform pans and zooms. Nothing stops at an edge. The captions scale with the frames, and a screen keeps its window at any zoom, because the iframe is scaled and not resized. The zoom runs from 5% to 400%. While the script runs, a frame takes no pointer, so a drag over a frame pans the board, and a click on a frame selects the element under it in the screen, as [the selected element](selection.md) says. **Open full window** is the way to click through a screen.

The grid lines of the ground belong to the surface. A cell is 24 layout pixels, so it is drawn at 24 times the zoom on the screen, and the lines move with the pan, so a line stays under the same place of a frame at every zoom. A line is one screen pixel wide at every zoom. The lines fade as the cells get small, from full strength at a cell of 16 screen pixels (a zoom of about 67%) to none at 8 (about 33%), so a board that is fitted whole has a plain ground. The script writes the view into three custom properties of `.board`, `--board-pan-x`, `--board-pan-y` and `--board-scale`, and `board.css` draws the lines and their fade from them.

### Gestures

| Input | What it does |
|---|---|
| Ctrl or Cmd with the wheel, or a trackpad pinch | Zooms around the pointer. |
| The wheel, or a two-finger scroll | Pans. Shift with a wheel that turns only up and down pans sideways. Over the list of screens or of comments, the wheel scrolls the list. |
| A drag while Space is held | Pans. |
| A drag with the middle button | Pans. |
| A drag with the main button | Pans, except in comment mode. |
| A click on an element of a screen | Selects the element, outside comment mode. See [the selected element](selection.md). |
| A click on the ground | Clears the selection. |
| `+` or `=`, and `-` | Zooms in and out by a factor of 1.25, about the middle of the board. |
| `0` | Sets the zoom to 100%, about the middle of the board. |
| `1` | Fits the whole board in the window. |
| `[` or `ArrowLeft` | Flies to the state before, in reading order. |
| `]` or `ArrowRight` | Flies to the state after, in reading order. |
| `ArrowUp` or `ArrowDown` | Flies to the state above or below, in the next line up or down: the one in the same column, or the nearest if that line is shorter. Nothing happens beyond the first line or the last. In a tower, they step as `[` and `]` do. |
| `C` | Turns comment mode on or off. See [review comments](comments.md#what-a-board-shows). |
| `Ctrl+\` or `Cmd+\` | Hides or shows the board's UI (the header, the lists, the toolbar and the pins), leaving the canvas whole in the window. |
| `Esc` | Closes the list of boards if it is open. Otherwise it drops an open comment form. If there is none, it leaves comment mode. If comment mode is off, it clears the selected element. If there is none, it closes the open comment. |

A press moves nothing until the pointer has moved 4 pixels, so a click is still a click. No key acts while Ctrl, Cmd or Alt is held, except `Ctrl+\` or `Cmd+\`, or while a text field has the focus. A key that the focused control acts on does what the browser does with it. Space presses a focused button, checks a focused radio button or check box, and starts no pan. An arrow key on a focused radio button or slider moves it.

While the UI is hidden, a small button at the bottom right shows the shortcut and brings the UI back when clicked. Panning, zooming, fitting and stepping through the states use the whole window, and the theme in force stays. Commenting and element selection pause until the UI returns, and an address ending in `#comment-<id>` brings the UI back.

### The height of a frame

The `height` of an iframe is the height of the window that the frame stands for, such as 800 for a desktop window, and it is the least height of the frame. When the page of a screen is taller than that window, the script makes the frame as tall as the page. No frame scrolls, and no scrollbar takes width from a screen. A screen that lays itself out to its window, such as a body of `100vh` with a box inside that scrolls, has a page that is not taller than its window, so its frame keeps the `height`.

- **What it reads.** The script reads the document of the iframe, which it can for a screen of the server that serves the board. It cannot for a board opened from a file, or for a screen of another origin. Then it does nothing, and the frame has the `height` that was written.
- **When.** When an iframe has loaded, when a change to a screen draws a frame again, and when a frame first shows after its theme was not in force. An iframe that is not shown has no layout to measure, so until then it stands at the height of the iframe of the other theme. There is no observer. A frame is measured once for each load of its screen.
- **How.** The page is measured with the iframe at the height that was written and with its scrollbar off. So a rule such as `100vh` cannot chase the frame, and a scrollbar cannot make lines wrap that do not wrap once the frame is tall enough. The script then looks once more at the frame's new height, and grows it again if the page is still taller. A load takes at most two looks. A browser that ignores the scrollbar switch measures the page with its scrollbar, and the frame comes out taller than its page and never shorter.
- **The size.** The size in the caption, `.board-frame__size`, and in the list of screens is the size the frame has now, such as `1280 x 1420`. The markup keeps what the author wrote, and the caption shows that again while the frame stands at the height that was written.
- **The view stays.** Frames load as they come near the view, so a frame can grow while a person looks at another part of the board. The board keeps the place under the middle of the free part of the window where it is. It reads the nearest state title or frame before the change and after it, and pans the view by what that element moved, whether the frame that grew is above it, so that a line below it moves down, or is in its line and makes the line taller. A view that was fitted, by an address, a click in the list, **Fit** or a key, and has not moved since, is fitted again to the same state, frame or board, so that a state stays whole in the window while its frames load. A pan, a zoom or a press on the board ends that.
- **Pins.** A pin is measured from the corner of the frame in the screen's own pixels, so a frame that grows downward does not move it.

### The list of screens

The script builds a list at the left of the board from the board's markup, so a board holds no list of its own. The list names each state by its `h2`, and under it each frame by its name and the size the frame has now. It starts open when the board is 720 pixels wide or more, and its head, **Screens**, closes and opens it. A click on a state or a frame flies the view to it, fitted to the free part of the window, at no more than 100%. The state nearest the middle of the view is marked with `aria-current`. A fly takes 260 milliseconds, and it is a jump when the viewer's system asks for reduced motion.

### The toolbar

The toolbar at the top right of the board has buttons to zoom out and in, the zoom as a number, **Fit**, which fits the whole board, **Comment**, which turns comment mode on, and a `?` whose title names the gestures. The Zoom switch in the header shares the zoom. The option whose number is the zoom is checked, and neither is checked at any other zoom.

### Links to a state

An address that ends in the `id` of a state, such as `boards/month.html#month-empty`, opens the board fitted to that state. With no fragment, the board opens at the top, as wide as the window allows, at no less than 50% and no more than 100%, so a board of many states opens on its first at a size that reads, and **Fit** shows all of them. A click on a state or a frame in the list writes the state's `id` into the address with `history.replaceState`, so the address is a link to where the person is. A change of the fragment while the board is open flies to the state. A pan or a zoom does not change the address. An address that ends in `#comment-<id>` opens [a comment](comments.md#what-a-board-shows).

### When a file changes

While `unbuilt serve` runs, a board shows a change to the folder without a reload, and it keeps its pan, zoom, theme, open comment and comment mode. The server tells the page which files changed, as [live updates](comments.md#live-updates) describes, and `board.js` decides what each one means for the board. A change made while the board loads, before it listens, is told to it as soon as it listens, so a screen edited the moment the board opens is drawn again too.

| What changed | What the board does |
|---|---|
| A screen that a frame shows | It loads that screen again in every frame that shows it, in both themes, and each frame keeps its theme pin. |
| A stylesheet, an image, a font or any other file under the product that is not a page or a note | It loads every frame again, and asks for its own stylesheets again, without reloading the board. |
| The comment file of this board, `<product>/comments/<board>.jsonl`, as when an agent runs `unbuilt comments resolve` | It reads the comments again, and the pins and the list change in place. |
| The board's own page, or `board.js` | The page reloads. The board starts again as it opens from its address, at the top, or at the state or the comment that the address names, and the pan and the zoom are lost. |
| Another page, such as a screen that no frame here shows, a component page, another board or the index, the comment file of another board, or a `.json`, `.md`, `.toml` or `.txt` file | Nothing. |
| Nothing is known, as after the server stopped and started again | The page reloads. |

A frame is not replaced by a reload. A copy of its iframe loads out of sight beside it, takes its place when it has loaded, and the old one goes. So the old drawing stays until the new one can be drawn, and the frame does not flash. The frame takes the height of the new page in the same step, so a screen that you make taller grows its frame while the view stays where it is. A frame that has not started to load, because it is far from the view or its theme is not in force, is left to load when it is needed, and then it loads the file as it is. Nothing moves the canvas or takes the focus, and a frame that had the focus gets it back.

A form that is open in the list of comments is not touched. Its text, its entry and its pin stay as they are while the file changes under it, and the list reads the file again when the form is saved or closed.

A server run with `--no-reload` announces nothing, and a board opened from disk hears nothing. Both behave as before: the page changes when it is reloaded by hand.

## A board without the script

With `board.js` missing or blocked, a board still works as a page. The canvas is a box that scrolls both ways under the header, with the states in their grid, and its ground is a fixed 24 pixels that scrolls with the content. The Theme and Zoom switches work, and a frame takes clicks and scrolls on its own. A frame has the `height` that was written, and scrolls inside when its screen is taller. The rules in `board.css` that read the `data-canvas` attribute, which the script adds, do nothing. The list of boards is a row of links under the header.
