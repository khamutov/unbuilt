# How-to guides

Each guide runs its commands from the design folder, `design/` in your repository, unless a step says otherwise. The guides use a product named `acme` with the class prefix `ac-`. Put your own names in their place. If you have not used unbuilt before, start with [the tutorial](tutorial.md).

The guides run `unbuilt generate .` after a change to a token, a page or the folder. It reads `unbuilt.toml` and writes every file that comes from the token sources, and the header of every page. Add `--check` to see the stale files without writing them. It needs no script, because the folder holds the arguments. [The command line](tokens.md#the-command-line) describes the low-level form, for a layout that this one does not fit.

## Start a design folder

You need unbuilt [installed](../README.md#install) and a git repository for your product. The binary holds the example, so you need no clone of unbuilt.

1. From the root of your repository, start the product `acme` in a folder named `design`:

	```sh
	unbuilt init design acme
	```

	It writes `design/acme/` from the example, with `acme` where the example says `almanac`, `Acme` where it says `Almanac`, and `ac-` where its classes start with `al-`. It then writes the generated files, as `unbuilt generate design` does, and `design/unbuilt.toml`. It prints a line for each file it wrote.

	The pages show the product as its name with a capital, `Acme`. For another name, such as `ACME Web`, add `--title "ACME Web"`. It goes in the pages and in `design/unbuilt.toml` as the key `title`, and the header of every page shows it from then on. See [the title](design-folder.md#the-title).

	The class prefix is the first two letters of the name and a dash. Give another with `--prefix`, as in `--prefix web-`. A prefix is words of lower-case letters and digits that each end with a dash. `unbuilt init` refuses one that starts a class of the tool, such as `site-` or `text-`. See [class names](design-folder.md#class-names).

	`unbuilt init` never overwrites. When `design/acme` is there, or `design/unbuilt.toml` names `acme` already, it stops and writes nothing.

2. Go to `design/` and run both checks. The first prints a line that starts with `ok:`. The second exits with 0.

	```sh
	unbuilt check .
	unbuilt generate . --check
	```

3. Run `unbuilt serve .` and open the address it prints.
4. Open `design/unbuilt.toml`. It names the release that `unbuilt --version` prints, so that every contributor runs the same one. In `forbid`, list the paths that lead to your app, so that no page reaches into it, as in `forbid = ["../app"]`. It starts empty.

You now have a working design folder that still draws the example's calendar screens under your product's name. Change the title and the text of `acme/index.html`, then replace the tokens, the components, the screens and the boards with your own, using the guides below. Delete a page you do not need, and remove its link from the index.

To add a second product, run `unbuilt init design acme-web --prefix aw-`. `acme-web` would get `ac-` by default, the prefix of `acme`, and `unbuilt init` refuses a prefix that another product of the file has. When `design/unbuilt.toml` is there, `unbuilt init` adds a `[product.acme-web]` table at its end and keeps every other byte of the file. It refuses a file that is not valid for this release of unbuilt, and a file that names another release.

## Add a component

1. Write the stylesheet, `acme/components/<name>.css`. Start every class with your prefix, as in `ac-badge` and `ac-badge--late`. Take every color from a token, as in `var(--status-late)`, and every type style from a `text-` class in the markup.
2. Write the page, `acme/components/<name>.html`. Copy a component page of the example, and keep its `<head>` links, its chrome markers and its `<main>`. Link your stylesheet after `base.css`.
3. Draw one figure for each state of the component. Put each specimen in a stage, `<div class="spec-stage ac-app text-body-m">`, and say in the caption which state it is. A state that a still page cannot be in, such as a hover, is forced by a class of your own, such as `ac-is-hover`.
4. Link the page in `<section id="components">` of `acme/index.html`.
5. Run `unbuilt generate .`. It writes the header between the chrome markers of the new page.
6. Run `unbuilt check .`, and fix each problem it prints. [The check](check.md) says what each rule holds.
7. Open the page with `unbuilt serve .`, in the light and the dark theme.

## Add a screen and show it on a board

1. Draw every part of the screen that no component has yet, as a component first.
2. Write the screen, `acme/screens/<name>.html`. Copy a screen of the example. Link `../tokens.css`, `../themes.css`, `../components/base.css`, the stylesheet of each component it uses, and `screen.css`. Keep `<span id="pin-light"></span><span id="pin-dark"></span>` at the start of the body.
3. Copy the markup of each component from its page. Link to another screen by its file. Write a link to a screen that is not drawn as `href="#"` with `title="Not drawn yet"`.
4. Choose the board of the screen's flow. To start a new board, copy `boards/month.html`, keep its chrome markers and its `<script src="../board.js"></script>`, give it an `<h1>`, which names it in the list of boards, and link it in `<section id="screens">` of the index. The order of the links is the order of the list.
5. Add a state for the screen to the board. A state is a `<section class="board-flow">` with an `id` and an `<h2>`. In it, add a frame for each width. A frame has two iframes of the screen, one with `data-pin="light"` and `#pin-light` at the end of its `src`, and one with `data-pin="dark"` and `#pin-dark`. [The markup of a board](boards.md#the-markup-of-a-board) shows a whole state.
6. Set the `height` of each frame's iframes to the height of the window the frame stands for, such as 800 for a desktop window. Do not measure the screen. When the screen is taller, `board.js` grows the frame to the page, as [the height of a frame](boards.md#the-height-of-a-frame) says.
7. If you made a new board, run `unbuilt generate .`. It adds the board to the list in the header of every board.
8. Run `unbuilt check .`. The rule `board` fails until a frame shows the new screen.
9. Open the board with `unbuilt serve .`. Look at each frame in both themes, and open the screen full-window.

## Regenerate after a token changes

1. Change the token in `acme/acme.tokens.json`. [The token source](tokens.md) says what the reader accepts.
2. Run `unbuilt generate .`. It prints `wrote` before each file it changed. If it prints `error:`, the source is refused, and no file is written.
3. Run `unbuilt check .`.
4. Commit the source and the generated files together. A commit of the source without them fails `unbuilt generate . --check` in a fresh checkout, which exits with 1 and prints `STALE` before each file that differs.

## Keep a copy of the generated CSS in the app

The app loads its own `tokens.css`, and the design folder generates it. A copy keeps the two the same.

1. Add a `copies` table to the product in `design/unbuilt.toml`. Each key is an emitter, and each path is from `design/`:

	```toml
	[product.acme.copies]
	css = ["../app/src/tokens.css"]
	```

2. Run `unbuilt generate .`. It writes the copy with the same bytes as `acme/tokens.css`, and makes the folders on its way.
3. Commit the copy with the generated files. From now on `unbuilt generate . --check` exits with 1 when the copy is edited or gone.

## Act on review comments as an agent

`unbuilt guide` prints these steps, and the rest of the method an agent needs, from the installed binary. Point your agent at it from your `AGENTS.md`. See [working with a coding agent](../README.md#working-with-a-coding-agent).

1. List the open comments:

	```sh
	unbuilt comments list .
	```

	Each comment names the board file, the screen file, the frame, the point, and the element under the pin: its `target` and `target text`, and `element at`, the line and the column of its start tag in the screen file, as `acme/screens/month.html:40:27`. A line under `element at` says when the page has changed since the pin and the line may be a neighbour. `not found:` says why no line is given.

2. Open the screen file at `element at`. Without a line, find the element from `target` and `target text`. Make the change in the screen, or in the component's page and stylesheet when the change belongs to the component.
3. If you changed the token source or added a page, run `unbuilt generate .`. Then run `unbuilt check .`.
4. Answer the comment. To close it, say what changed:

	```sh
	unbuilt comments resolve . acme month 1 --note "The Edit link is a button now."
	```

	To ask a question and leave it open, reply instead:

	```sh
	unbuilt comments reply . acme month 1 "Bigger than the date, or as big?"
	```

5. Run `unbuilt comments check .`.
6. Commit the comment file, `acme/comments/<board>.jsonl`, in the same commit as the change that answers it.
7. Later, remove the resolved comments, in a commit after the one that answered them. Their answers stay in git history. See what would go, then prune:

	```sh
	unbuilt comments prune . --dry-run
	unbuilt comments prune .
	```

	Each command prints one line for each comment file with a resolved comment, and a total. When a comment file is broken, `prune` prints the problems and writes nothing. Commit the changed files. [The comments reference](comments.md#pruning-resolved-comments) says what a prune keeps.

## Act on the element a reviewer selected as an agent

The reviewer says "this one" or "the selected one". They clicked an element on a board, so you can ask for it. You need `unbuilt serve` running on the design folder, and its port, which is 8765 when `serve` was given none.

1. Ask for the selection:

	```sh
	unbuilt selection . 8765
	```

	It prints the board file, the flow, the screen file, the frame's width and theme, the `target` and its text, and `element at`, the line and the column of the element's start tag in the screen file, as `acme/screens/month.html:40:27`. Under `markup:` it prints the element itself, from its start tag to its end tag, and cuts it after 40 lines with a line that says how many were left out.

2. Open the screen file at `element at`. A line under `element at` says when the page has changed since the click, so check that the element is the one the reviewer means. `not found:` says why no line is given. Then find the element from the target and its text, or ask the reviewer to click it again.
3. When the command prints `Nothing is selected`, ask the reviewer to click the element on the board. Do not use an earlier selection.
4. When it exits with 1, read the `error:` line. No server answers on that port, what answers is not `unbuilt serve`, or the server serves another folder than this one. The message names the `unbuilt serve` command that starts the right server. Never act on the selection of the server of another folder.
5. Make the change, then run `unbuilt generate .` and `unbuilt check .` as for a comment. A selection is not a comment, so nothing is written to the folder and there is nothing to answer. A note that must last is a comment, which the reviewer leaves on the board.

`unbuilt selection . 8765 --json` prints the same as one JSON object, or `null`. [The selected element](selection.md) describes the output and the exit codes.
