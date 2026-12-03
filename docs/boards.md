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

A board links `../tokens.css`, `../themes.css`, `../site.css` and `../board.css`, holds the chrome markers, and loads `../board.js` before `</body>`. This is one row of the example, with one frame:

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
| `.board`, and one `.board-canvas` in it | The check, and `board.js`, which moves and scales the canvas. |
| `section.board-flow` with an `id` | A row, which is one state of a flow. The check wants a unique `id`. `board.js` flies to it from the address, and a comment names it. |
| The `h2` of a row | The check wants text in it. The list of screens shows it. |
| `figure.board-frame` | One frame. Its `.board-frame__name` and `.board-frame__size` name it in the list of screens. |
| `.board-frame__open` with `data-pin` | A link that opens the screen full-window, in the theme the board shows. |
| `.board-frame__stage` | The box that holds the two iframes. A pin on a screen is measured from its corner. |
| `iframe` with `data-pin`, `src`, `title`, `width` and `height` | The check holds it to [the rule `frame`](check.md#frame). The `width` is the width of the window, and the comment check matches a comment's frame by `src`, `width` and `data-pin`. |

A board is listed in the `<section id="screens">` of the product's index, and every screen is shown by a frame on some board. See [the rule `board`](check.md#board).

## Why a frame is an iframe drawn twice

A frame could hold a copy of the screen's markup. It holds an iframe of the screen's own page instead, so the screen has one source, and a change to the screen reaches every board that shows it. The iframe is also a real window of its `width`. Container queries, line wraps and scrollbars come out as they would in an app of that width, at any zoom of the board.

The Theme switch in the header cannot reach into an iframe, which is another document. So a frame is drawn twice, one iframe pinned to each theme by the end of its address, `#pin-light` or `#pin-dark`. `themes.css` reads the pin with `:target` on the screen's pin element, so the screen draws that theme whatever the viewer's system is. The board marks each iframe with `data-pin`, and `themes.css` hides the iframes of the theme that is not in force. The cost is a second document for each frame. The example sets `loading="lazy"`, which lets a browser put off an iframe that is hidden.

A screen that grows taller than its frame gets a scrollbar, which takes width from the window and can change how lines wrap. The example sets each frame's `height` so that the whole screen fits.

## The theme and zoom switches

The header of every page that is not a screen has a Theme switch with three options, System, Light and Dark. They are radio buttons with the ids `theme-system`, `theme-light` and `theme-dark`, and CSS reads them, so the switch needs no script. System follows the viewer's setting. The choice does not carry over to another page.

| Way to pin a theme | Where it works |
|---|---|
| The Theme switch | The whole page, and on a board, which iframe of each frame shows. |
| `data-theme="light"` or `data-theme="dark"` on an element | That element and its children. |
| An address that ends in `#pin-light` or `#pin-dark` | A page that holds an element with that id, such as a screen. |

The header of a board also has a Zoom switch with two options, 50% and 100%, with the ids `zoom-50` and `zoom-100`. 50% is checked when the page opens. Without `board.js`, the switch sets the CSS `zoom` of each `.board-frame__stage`. The screen inside keeps its window, so only the drawing is smaller, and the captions keep their size. With `board.js`, the switch sets the zoom of the whole canvas.

## What board.js adds

`board.js` is the one script of the design. It has no dependency and keeps nothing between visits except what the address holds. It reaches only the server that served the page, for the comments of the board.

### A canvas

The script makes `.board` a window and `.board-canvas` one surface in it, which a transform pans and zooms. Nothing stops at an edge. The captions scale with the frames, and a screen keeps its window at any zoom, because the iframe is scaled and not resized. The zoom runs from 5% to 400%. While the script runs, a frame takes no pointer, so a drag over a frame pans the board. **Open full window** is the way to click inside a screen.

### Gestures

| Input | What it does |
|---|---|
| Ctrl or Cmd with the wheel, or a trackpad pinch | Zooms around the pointer. |
| The wheel, or a two-finger scroll | Pans. Shift with a wheel that turns only up and down pans sideways. Over the list of screens or of comments, the wheel scrolls the list. |
| A drag while Space is held | Pans. |
| A drag with the middle button | Pans. |
| A drag with the main button | Pans, except in comment mode. |
| `+` or `=`, and `-` | Zooms in and out by a factor of 1.25, about the middle of the board. |
| `0` | Sets the zoom to 100%, about the middle of the board. |
| `1` | Fits the whole board in the window. |
| `[`, `ArrowUp` or `ArrowLeft` | Flies to the row before. |
| `]`, `ArrowDown` or `ArrowRight` | Flies to the row after. |
| `C` | Turns comment mode on or off. See [review comments](comments.md#what-a-board-shows). |
| `Esc` | Drops an open comment form. If there is none, it leaves comment mode. If comment mode is off, it closes the open comment. |

A press moves nothing until the pointer has moved 4 pixels, so a click is still a click. No key acts while Ctrl, Cmd or Alt is held, or while a text field has the focus. An arrow key on a focused radio button moves the radio button.

### The list of screens

The script builds a list at the left of the board from the board's markup, so a board holds no list of its own. The list names each row by its `h2`, and under it each frame by its name and size. It starts open when the board is 720 pixels wide or more, and its head, **Screens**, closes and opens it. A click on a row or a frame flies the view to it, fitted to the free part of the window, at no more than 100%. The row nearest the middle of the view is marked with `aria-current`. A fly takes 260 milliseconds, and it is a jump when the viewer's system asks for reduced motion.

### The toolbar

The toolbar at the top right of the board has buttons to zoom out and in, the zoom as a number, **Fit**, which fits the whole board, **Comment**, which turns comment mode on, and a `?` whose title names the gestures. The Zoom switch in the header shares the zoom. The option whose number is the zoom is checked, and neither is checked at any other zoom.

### Links to a row

An address that ends in the `id` of a row, such as `boards/month.html#month-empty`, opens the board fitted to that row. With no fragment, the board opens at the top, as wide as the window allows, at no less than 50% and no more than 100%. A click on a row or a frame in the list writes the row's `id` into the address with `history.replaceState`, so the address is a link to where the person is. A change of the fragment while the board is open flies to the row. A pan or a zoom does not change the address. An address that ends in `#comment-<id>` opens [a comment](comments.md#what-a-board-shows).

## A board without the script

With `board.js` missing or blocked, a board still works as a page. The canvas is a box that scrolls both ways under the header, the Theme and Zoom switches work, and a frame takes clicks and scrolls on its own. The rules in `board.css` that read the `data-canvas` attribute, which the script adds, do nothing.
