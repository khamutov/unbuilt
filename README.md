# unbuilt

unbuilt keeps the UX design of a product in git, as static HTML and CSS. A browser opens the pages with no build step, and a coding agent reads and changes them like any other file. A screen is drawn here before the app builds it, so the design leads and the app matches it. `unbuilt check` holds the pages to rules a program can verify, and the review comments that a person pins on a screen are files committed beside the pages.

A design folder has four layers:

- **Tokens.** One JSON file in the Design Tokens format names every color, length and text style. `unbuilt generate .` writes the CSS that the pages and the app load.
- **Components.** One page for each component, drawing every state of it from the tokens.
- **Screens.** One page for each state of a window of the app, built from the components' markup.
- **Boards.** One page for each flow, laying its screens out in a grid, left to right, at real widths in both themes. A reviewer pins comments on a board.

## Install

unbuilt is one Rust binary. It is not on crates.io, so install it from the repository:

```sh
cargo install --git https://github.com/khamutov/unbuilt --locked
```

It needs Rust 1.89 or later.

A project that checks generated files byte for byte should pin a release, so that every contributor runs the same one. Add the tag, and a folder of the project to install into:

```sh
cargo install --git https://github.com/khamutov/unbuilt --tag v0.5.3 --locked --root .tool
.tool/bin/unbuilt --version
```

`--version` prints `unbuilt 0.5.3`.

Name the release in `unbuilt.toml` too, as `unbuilt = "0.5.3"`. `unbuilt check` and `unbuilt generate` then refuse to run as another release, and the message says which one to install. See [the release](docs/design-folder.md#the-release).

## Try the example

The repository holds an example design folder for Almanac, a made-up app that keeps one note for each day of a month.

```sh
git clone https://github.com/khamutov/unbuilt
cd unbuilt/examples
unbuilt check .
unbuilt generate . --check
unbuilt serve .
```

`unbuilt check .` prints a line that starts with `ok:` and exits with 0. `unbuilt generate . --check` prints `current` before each generated file and exits with 0. `unbuilt serve .` prints the address to open, `http://127.0.0.1:8765/almanac/`, and serves until you stop it. Open a board from the Screens section of that page to pan, zoom, select an element and pin comments. The picker at the top of the panel at the left of a board goes to the other board.

## Start your own

```sh
unbuilt init design acme
unbuilt serve design
```

`unbuilt init design acme` writes a starting product, `design/acme/`, from the example, and the `design/unbuilt.toml` that names it. Its pages still draw the example's calendar screens under your product's name, and you replace them with your own. [The tutorial](docs/tutorial.md) goes on from here, step by step, to a component, a screen and a board of your own. [Start a design folder](docs/how-to.md#start-a-design-folder) is the short recipe.

## Commands

| Command | What it does |
|---|---|
| `unbuilt init DIR PRODUCT [--prefix PREFIX] [--title TEXT]` | Starts a product from the example, in the design folder `DIR`. It writes the hand-written files under `DIR/PRODUCT` with the example's names changed to the product's, writes the generated files, and makes `DIR/unbuilt.toml` or adds the product at the end of the one that is there. `--title` names the product in the pages, for a name that is not its folder name with a capital, such as `ACME Web`. It never overwrites, and it writes nothing when it refuses. |
| `unbuilt generate DIR [--check]` | Reads `DIR/unbuilt.toml` and writes everything for every product it names: the CSS and the token pages from the token source, the header of every page, the three files of the tool, and the copies. With `--check` it writes nothing and exits with 1 when a file is stale. |
| `unbuilt generate SOURCE --write EMITTER=PATH... [--chrome DIR...] [--title TEXT] [--check]` | The low-level form, for one token source and the files you name. See [the command line](docs/tokens.md#the-command-line). |
| `unbuilt check DIR` | Prints each page or stylesheet that breaks a rule, and exits with 1 when there is one. |
| `unbuilt serve DIR [PORT] [--bind ADDR] [--no-reload]` | Serves the design folder on 127.0.0.1, port 8765 by default, saves the comments of the boards, and shows a change to a file in the pages that are open. `--bind ADDR` listens on another IP address, such as `0.0.0.0`, and relaxes `Host` and `Origin` checks when the address is not loopback. `--no-reload` serves each file as it is. |
| `unbuilt comments list DIR [--all] [--board NAME] [--json]` | Prints the open comments of every board, with the files and the place each one points at, down to the line of the element in the screen file. |
| `unbuilt comments reply DIR PRODUCT BOARD ID TEXT` | Adds a reply by the agent. |
| `unbuilt comments resolve DIR PRODUCT BOARD ID [--note TEXT]` | Marks a comment resolved. `reopen` takes the same arguments and marks it open. |
| `unbuilt comments prune DIR [--board NAME] [--dry-run]` | Removes every resolved comment from the comment files. With `--dry-run` it says what it would remove and writes nothing. |
| `unbuilt comments check DIR` | Prints each comment file that is broken, and each comment that points at something its board no longer has. It only warns when an element is gone from its screen. |
| `unbuilt selection DIR [PORT] [--json]` | Asks the `unbuilt serve` of `DIR` on 127.0.0.1, port 8765 by default, which element a reviewer has selected on a board, and prints the screen file with the line and column of the element, the frame it was selected in, and its markup. With nothing selected it says so. It exits with 1 when no server answers, and when the server serves another folder. |
| `unbuilt guide` | Prints the instructions for a coding agent that works in a design folder. |

## Working with a coding agent

`unbuilt guide` prints the method for an agent: the layers, the files it must not edit, the loop of `generate` and `check`, how to add a token, a component, a screen and a board, what each rule of the check means, and how to answer review comments, and how to find the element a reviewer selected. The binary holds the text, so it matches the release you installed and needs no network.

Add one line to the `AGENTS.md` of your project:

```
Before you work in the design folder, run `unbuilt guide` and follow it.
```

## Documentation

- [The tutorial](docs/tutorial.md) starts a design and draws a component, a screen and a board, one step at a time.
- [The design folder](docs/design-folder.md) describes the layout, `unbuilt.toml` with its release, its title and its copies, the class names, and what a product provides.
- [The token source](docs/tokens.md) describes the format, what the reader refuses, the command line of `generate`, and what each emitter writes.
- [The check](docs/check.md) lists each rule, its problem lines, and the exit codes.
- [Screens and boards](docs/boards.md) describes the markup of a board, the theme pins, and what `board.js` adds.
- [Review comments](docs/comments.md) describes the comment file, the endpoint that saves it, and the commands.
- [The selected element](docs/selection.md) describes the click that selects an element, the endpoint that holds it, and `unbuilt selection`.
- [How-to guides](docs/how-to.md) start a design folder, add a component or a screen, change a token, and act on comments or on a selected element.

## Tests

`cargo test` also runs the board, `board.js` and `board.css` as `unbuilt serve` sends them, in a headless Chrome or Chromium that it finds by the path in `UNBUILT_CHROME` or in the usual places of macOS and Linux. Without one, each browser test prints a line that starts with `SKIP` and passes, unless `UNBUILT_BROWSER=required` is set, as CI sets it.

## License

ISC. See [LICENSE](LICENSE).
