# How-to guides

Each guide runs its commands from the design folder, `design/` in your repository, unless a step says otherwise. The guides use a product named `acme` with the class prefix `ac-`. Put your own names in their place.

The guides run `unbuilt generate .` after a change to a token, a page or the folder. It reads `unbuilt.toml` and writes every file that comes from the token sources, and the header of every page. Add `--check` to see the stale files without writing them. It needs no script, because the folder holds the arguments. [The command line](tokens.md#the-command-line) describes the low-level form, for a layout that this one does not fit.

## Start a design folder by copying the example

You need unbuilt [installed](../README.md#install), a clone of its repository, and a git repository for your product.

1. From the root of your repository, copy the example into it:

	```sh
	cp -R path/to/unbuilt/examples design
	```

2. Give the product folder and the token source your product's name. The name of the source names the product in the header of every page.

	```sh
	mv design/almanac design/acme
	mv design/acme/almanac.tokens.json design/acme/acme.tokens.json
	```

3. Write `design/unbuilt.toml`. Set `unbuilt` to the release that `unbuilt --version` prints, so that every contributor runs the same one. In `forbid`, list the paths that lead to your app, so that no page reaches into it.

	```toml
	unbuilt = "0.3.0"
	forbid = ["../app"]

	[product.acme]
	prefix = "ac-"
	```

4. Replace the example's class prefix, `al-`, with yours in every page and stylesheet:

	```sh
	find design/acme \( -name '*.html' -o -name '*.css' \) -exec perl -pi -e 's/(?<![\w-])al-/ac-/g' {} +
	```

5. Go to `design/` and run `unbuilt generate .`. It rewrites the generated files, whose first line names the new source, and the header of every page.
6. Run the check. It prints a line that starts with `ok:`.

	```sh
	unbuilt check .
	```

7. Run `unbuilt serve .` and open the address it prints.

You now have a working design folder that still draws Almanac. Change the title and the text of `acme/index.html`, then replace the tokens, the components, the screens and the boards with your own, using the guides below. Delete a page you do not need, and remove its link from the index.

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
5. Add a row for the screen to the board. A row is a `<section class="board-flow">` with an `id` and an `<h2>`. In it, add a frame for each width. A frame has two iframes of the screen, one with `data-pin="light"` and `#pin-light` at the end of its `src`, and one with `data-pin="dark"` and `#pin-dark`. [The markup of a board](boards.md#the-markup-of-a-board) shows a whole row.
6. Set the `height` of each frame's iframes so that the whole screen fits at that width.
7. If you made a new board, run `unbuilt generate .`. It adds the board to the list in the header of every board.
8. Run `unbuilt check .`. The rule `board` fails until a frame shows the new screen.
9. Open the board with `unbuilt serve .`. Look at each frame in both themes, and open the screen full-window.

## Regenerate after a token changes

1. Change the token in `acme/acme.tokens.json`. [The token source](tokens.md) says what the reader accepts.
2. Run `unbuilt generate .`. It prints `wrote` before each file it changed. If it prints `error:`, the source is refused, and no file is written.
3. Run `unbuilt check .`.
4. Commit the source and the generated files together. Until you do, `unbuilt generate . --check` exits with 1 and prints `STALE` before each file that differs.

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

	Each comment names the board file, the screen file, the frame, the point, and the element under the pin as `target` and `target text`.

2. Open the screen file, and find the element from `target` and `target text`. Make the change in the screen, or in the component's page and stylesheet when the change belongs to the component.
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
