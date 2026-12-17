//! The command line: `unbuilt init` starts a product from the example, `unbuilt generate` writes the
//! files that come from the token sources, `unbuilt check` holds the pages and stylesheets to
//! their rules, `unbuilt serve` serves the folder, and `unbuilt comments ...` lists the comments of
//! the boards, answers them and checks the files, `unbuilt selection` prints the element that a
//! reviewer has selected on a board, and `unbuilt guide` prints the instructions for a coding
//! agent. Every command writes its answer to the writers it is given, so the whole of it
//! runs in a test without a process.

use crate::check::{Problem, TAG, check, locate};
use crate::comments::{Author, Comment, CommentFile, Op, Pin, Status, Text, apply};
use crate::folder;
use crate::generate::{self, Emitter, Outcome, Request};
use crate::init::{self, prefix::Prefix};
use crate::lint;
use crate::names::{BoardName, ProductName};
use crate::paths::{Design, Found, Place};
use crate::resolve::{How, Resolved, Unresolved, resolve_comment};
use crate::selection::{self, AskError, Chosen, Selection};
use crate::server::Server;
use crate::settings;
use crate::stamp::Stamp;
use crate::store::{self, Changed, StoreError};
use crate::title::Title;
use clap::{Parser, Subcommand, ValueEnum};
use serde::Serialize;
use std::ffi::OsString;
use std::io::Write;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::path::{Path, PathBuf};

const DEFAULT_BIND: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
/// The port that `serve` listens on and `selection` asks, when none is given.
const DEFAULT_PORT: u16 = 8765;
/// The lines of an element's markup that `selection` prints before it cuts the rest.
const MARKUP_LINES: usize = 40;

#[derive(Parser)]
#[command(name = "unbuilt", version, about = "The tool of the design folder", long_about = None)]
pub(crate) struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Start a product in the design folder from the example, and write its generated files.
    ///
    /// It writes the example's token source, components, screens, boards and index under
    /// DIR/PRODUCT with the example's names changed to the product's, then does what `unbuilt
    /// generate DIR` does for that product. DIR is made when it is not there. Its unbuilt.toml is
    /// made too, or, when there is one, ends with a new [product.PRODUCT] table and keeps every
    /// other byte. It never overwrites, and it writes nothing when it refuses.
    ///
    /// The pages show the product as its name with a capital, such as Acme-web. Give --title to
    /// name it otherwise, such as "ACME Web". The title goes in the new table, and in the pages
    /// where the example says Almanac.
    ///
    /// The new pages still draw the example's calendar screens. Replace them with your own.
    Init {
        /// The design folder, such as design. Use . for the folder you are in.
        dir: PathBuf,
        /// The product's name, which is also its folder: lower-case letters, digits and dashes.
        #[arg(value_parser = product)]
        product: ProductName,
        /// What every class of the product starts with, such as ac-. By default it is the first two
        /// letters of the name and a dash.
        #[arg(long)]
        prefix: Option<Prefix>,
        /// The name that the pages show, such as "ACME Web": one line of at most 80 characters. By
        /// default it is the name of the product with a capital, such as Acme-web.
        #[arg(long, value_name = "TEXT")]
        title: Option<Title>,
    },
    /// Write the files that come from the token sources, or with --check say which are stale.
    ///
    /// Given a design folder, which holds unbuilt.toml, it writes everything for every product that
    /// the file names: for a product NAME, NAME/tokens.css, themes.css, raw.html and semantic.html
    /// from NAME/NAME.tokens.json, the header of the pages, site.css, board.css and board.js, and
    /// the copies that the file names. It takes no --write, no --chrome and no --title.
    ///
    /// Given a token source, it is the low-level form: it writes the files that --write and
    /// --chrome name, and nothing else. It does not read unbuilt.toml, so --title gives it the
    /// title that the file holds for a product.
    Generate {
        /// A design folder that holds unbuilt.toml, or a token source such as
        /// almanac/almanac.tokens.json.
        #[arg(value_name = "DIR|SOURCE")]
        target: PathBuf,
        /// With a token source, a file to write, as EMITTER=PATH, such as css=tokens.css. Repeat it
        /// for more files.
        #[arg(long = "write", value_name = "EMITTER=PATH", value_parser = output)]
        outputs: Vec<(Emitter, PathBuf)>,
        /// With a token source, a product folder. The run writes the header between the chrome
        /// markers of its pages, and site.css, board.css and board.js at its root.
        #[arg(long, value_name = "DIR")]
        chrome: Vec<PathBuf>,
        /// With a token source, the name that the pages show, as the key title does in
        /// unbuilt.toml. By default it is the name of the source with a capital, such as Almanac.
        #[arg(long, value_name = "TEXT")]
        title: Option<Title>,
        /// Write nothing, and exit 1 when a file differs from what would be written.
        #[arg(long)]
        check: bool,
    },
    /// Fail when a page or a stylesheet of the design folder breaks a rule. Writes nothing.
    Check {
        /// The design folder, which holds unbuilt.toml.
        dir: PathBuf,
    },
    /// Serve the design folder as static files, with the endpoint that saves comments.
    /// A page that is open shows a change to the folder.
    Serve {
        /// The design folder.
        dir: PathBuf,
        /// The port to listen on.
        #[arg(default_value_t = DEFAULT_PORT)]
        port: u16,
        /// The address to listen on. Non-loopback addresses (such as 0.0.0.0) relax Host and
        /// Origin checks.
        #[arg(long, value_name = "ADDR", default_value_t = DEFAULT_BIND, value_parser = bind_addr)]
        bind: IpAddr,
        /// Serve each file as it is on disk. Open pages do not follow changes to the folder.
        #[arg(long)]
        no_reload: bool,
    },
    /// Review comments on the boards of the design folder.
    Comments {
        #[command(subcommand)]
        command: CommentsCommand,
    },
    /// Print the element that a reviewer has selected on a board, where it is in the source.
    ///
    /// A reviewer selects an element by clicking it on a board that `unbuilt serve` serves. This
    /// asks that server, on 127.0.0.1, which element is selected, and prints the screen file with
    /// the line and column of the element, the board, the flow, the width and the theme it was
    /// selected in, its selector and text, and its own markup from its start tag to its end tag,
    /// cut after 40 lines. With nothing selected it says so and exits 0. It exits 1 when no
    /// server answers on the port, when what answers is not `unbuilt serve`, and when the server
    /// serves another folder than DIR, so that it never reports the selection of another project.
    Selection {
        /// The design folder that the server serves.
        dir: PathBuf,
        /// The port that `unbuilt serve` listens on.
        #[arg(default_value_t = DEFAULT_PORT)]
        port: u16,
        /// Print the selection as one JSON object, or `null` when nothing is selected.
        #[arg(long)]
        json: bool,
    },
    /// Print the instructions for a coding agent that works in a design folder.
    Guide,
}

#[derive(Subcommand)]
enum CommentsCommand {
    /// Print the open comments of every board, in words that need no other file to act on.
    List {
        /// The design folder.
        dir: PathBuf,
        /// The resolved comments too.
        #[arg(long)]
        all: bool,
        /// Only this board, by its file name without `.html`.
        #[arg(long, value_name = "NAME")]
        board: Option<String>,
        /// Print the comments as JSON.
        #[arg(long)]
        json: bool,
    },
    /// Answer a comment as the agent.
    Reply {
        dir: PathBuf,
        product: String,
        board: String,
        id: i64,
        /// Start it with `--` if it starts with a dash.
        text: String,
    },
    /// Mark a comment resolved. A note is added as a reply by the agent.
    Resolve {
        dir: PathBuf,
        product: String,
        board: String,
        id: i64,
        #[arg(long, value_name = "TEXT")]
        note: Option<String>,
    },
    /// Mark a comment open again. A note is added as a reply by the agent.
    Reopen {
        dir: PathBuf,
        product: String,
        board: String,
        id: i64,
        #[arg(long, value_name = "TEXT")]
        note: Option<String>,
    },
    /// Remove every resolved comment. The answer stays in git, in the commit that resolved it.
    Prune {
        /// The design folder.
        dir: PathBuf,
        /// Only this board, by its file name without `.html`.
        #[arg(long, value_name = "NAME")]
        board: Option<String>,
        /// Say what would be removed, and write nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// Fail when a comment file is broken or a comment points at nothing its board has.
    Check {
        /// The design folder.
        dir: PathBuf,
    },
}

/// Runs a command line and returns its exit code: 0 for success, 1 for a refusal or a problem
/// found, and 2 for a command that could not be understood or a folder that is not one.
pub fn run<I, T>(args: I, out: &mut dyn Write, err: &mut dyn Write) -> u8
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(error) => {
            let text = error.render().to_string();
            if error.use_stderr() {
                write!(err, "{text}").ok();
            } else {
                write!(out, "{text}").ok();
            }
            return u8::try_from(error.exit_code()).unwrap_or(2);
        }
    };
    match cli.command {
        Command::Init {
            dir,
            product,
            prefix,
            title,
        } => start(&dir, product, prefix, title, out, err),
        Command::Generate {
            target,
            outputs,
            chrome,
            title,
            check,
        } => generate(&target, outputs, chrome, title, check, out, err),
        Command::Check { dir } => check_pages(&dir, out, err),
        Command::Serve {
            dir,
            port,
            bind,
            no_reload,
        } => serve(&dir, bind, port, !no_reload, out, err),
        Command::Comments { command } => comments(command, out, err),
        Command::Selection { dir, port, json } => selected(&dir, port, json, out, err),
        Command::Guide => {
            write!(out, "{}", crate::guide::TEXT).ok();
            0
        }
    }
}

fn bind_addr(text: &str) -> Result<IpAddr, String> {
    if text.eq_ignore_ascii_case("localhost") {
        return Ok(IpAddr::V4(Ipv4Addr::LOCALHOST));
    }
    text.parse::<IpAddr>().map_err(|_| {
        format!("{text} is not an IP address or localhost, such as 127.0.0.1, 0.0.0.0 or ::1")
    })
}

fn product(text: &str) -> Result<ProductName, String> {
    ProductName::parse(text).map_err(|_| {
        "a product name is lower-case letters, digits and dashes, starts with a letter or a \
         digit, and is at most 64 long"
            .to_owned()
    })
}

fn output(text: &str) -> Result<(Emitter, PathBuf), String> {
    let emitters = || {
        Emitter::value_variants()
            .iter()
            .filter_map(|emitter| emitter.to_possible_value())
            .map(|value| value.get_name().to_owned())
            .collect::<Vec<_>>()
            .join(", ")
    };
    let Some((name, path)) = text.split_once('=') else {
        return Err(format!(
            "write each file as EMITTER=PATH, such as css=tokens.css, the emitters being {}",
            emitters()
        ));
    };
    match Emitter::from_str(name, false) {
        Ok(emitter) => Ok((emitter, PathBuf::from(path))),
        Err(_) => Err(format!(
            "{name} is not an emitter, the emitters are {}",
            emitters()
        )),
    }
}

/// Exits 0 when the product is started, and 2 when the prefix cannot be chosen, `init` refuses the
/// folder or `unbuilt.toml`, or a file cannot be written. Every refusal writes nothing. A write
/// that fails after others succeeded says which files are there.
fn start(
    dir: &Path,
    product: ProductName,
    prefix: Option<Prefix>,
    title: Option<Title>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let prefix = match prefix.map_or_else(|| Prefix::default_for(&product), Ok) {
        Ok(prefix) => prefix,
        Err(error) => {
            writeln!(
                err,
                "error: {error}. Give one with --prefix, such as --prefix ac-"
            )
            .ok();
            return 2;
        }
    };
    let start = init::Start {
        product,
        prefix,
        title,
    };
    let plan = match init::plan(dir, &start) {
        Ok(plan) => plan,
        Err(refused) => {
            writeln!(err, "error: {refused}").ok();
            writeln!(err, "Nothing was written.").ok();
            return 2;
        }
    };
    match init::apply(&plan) {
        Ok(written) => {
            for path in &written {
                writeln!(out, "wrote    {}", path.display()).ok();
            }
            writeln!(
                out,
                "Started the product {product}. Its pages still draw the example's calendar \
                 screens, and you replace them with yours. Run `unbuilt serve {}` to see them, and \
                 `unbuilt guide` to read the method.",
                quote(&dir.display().to_string()),
                product = start.product
            )
            .ok();
            0
        }
        Err(stopped) => {
            writeln!(err, "error: {}", stopped.failure).ok();
            if stopped.written.is_empty() {
                writeln!(err, "No file was written.").ok();
            } else {
                writeln!(
                    err,
                    "These files were written before it failed, and they are still there:"
                )
                .ok();
                for path in &stopped.written {
                    writeln!(err, "  {}", path.display()).ok();
                }
                writeln!(err, "Delete them, and run `unbuilt init` again.").ok();
            }
            2
        }
    }
}

/// Exits 0 when every file is written or current, 1 when `--check` finds a file that differs, and
/// 2 when the arguments do not fit one of the two forms, the settings or the source or a page is
/// refused, or a file cannot be read or written.
///
/// A target that is a folder is the form with no other argument, and a target that is not one is a
/// token source. A source that is not there is a source, so the run says it could not read it.
fn generate(
    target: &Path,
    outputs: Vec<(Emitter, PathBuf)>,
    chrome: Vec<PathBuf>,
    title: Option<Title>,
    check: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let shown = target.display();
    let is_folder = target.is_dir();
    let nothing_to_write = outputs.is_empty() && chrome.is_empty();
    let requests = match (is_folder, nothing_to_write && title.is_none()) {
        (true, true) => match folder_requests(target) {
            Ok(requests) => requests,
            Err(failure) => {
                writeln!(err, "error: {failure}").ok();
                return 2;
            }
        },
        (true, false) => {
            writeln!(
                err,
                "error: {shown} is a folder, and `unbuilt generate DIR` takes no --write, no \
                 --chrome and no --title, because {} names what it writes and holds the title. \
                 Those three options go with a token source, as in `unbuilt generate SOURCE \
                 --write EMITTER=PATH`",
                settings::FILE
            )
            .ok();
            return 2;
        }
        (false, _) if nothing_to_write => {
            writeln!(
                err,
                "error: {shown} is not a folder, so it is read as a token source, and a token \
                 source takes --write EMITTER=PATH or --chrome DIR. To write everything for a \
                 design folder, give the folder that holds {}",
                settings::FILE
            )
            .ok();
            return 2;
        }
        (false, _) => vec![Request {
            source: target.to_path_buf(),
            named_as: None,
            outputs,
            chrome,
            title,
        }],
    };
    let done = generate::plan_all(&requests).and_then(|plan| generate::settle(&plan, !check));
    let done = match done {
        Ok(done) => done,
        Err(failure) => {
            writeln!(err, "error: {failure}").ok();
            return 2;
        }
    };
    let mut stale = 0;
    for (path, outcome) in &done {
        let word = match outcome {
            Outcome::Current => "current ",
            Outcome::Stale => {
                stale += 1;
                "STALE   "
            }
            Outcome::Wrote => "wrote   ",
        };
        writeln!(out, "{word} {}", path.display()).ok();
    }
    if stale > 0 {
        let (from, rerun) = if is_folder {
            (
                format!("the token sources of the design folder `{shown}`"),
                format!(
                    "`unbuilt generate {}` without --check",
                    quote(&shown.to_string())
                ),
            )
        } else {
            (
                shown.to_string(),
                "`unbuilt generate` with the same arguments and without --check".to_owned(),
            )
        };
        writeln!(
            err,
            "{stale} generated file(s) differ from {from}. Run {rerun}, and commit the result."
        )
        .ok();
        return 1;
    }
    0
}

/// The requests for every product that the settings of the design folder `dir` name.
fn folder_requests(dir: &Path) -> Result<Vec<Request>, settings::SettingsError> {
    let settings = settings::read(dir)?;
    folder::requests(dir, &settings).map_err(|fault| settings::SettingsError::of(dir, fault))
}

/// Prints each problem as `file:line: [rule] message` and exits 1 when there is one. Exits 2 when
/// the folder is not one, its `unbuilt.toml` is missing or does not fit its products, or a file in
/// it cannot be read.
fn check_pages(dir: &Path, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    if !dir.is_dir() {
        writeln!(err, "error: {} is not a folder", dir.display()).ok();
        return 2;
    }
    let settings = match settings::read(dir) {
        Ok(settings) => settings,
        Err(failure) => {
            writeln!(err, "error: {failure}").ok();
            return 2;
        }
    };
    let report = match lint::check(dir, &settings) {
        Ok(report) => report,
        Err(failure) => {
            writeln!(err, "error: {failure}").ok();
            return 2;
        }
    };
    for problem in &report.problems {
        writeln!(err, "{problem}").ok();
    }
    if report.problems.is_empty() {
        writeln!(
            out,
            "ok: {} pages and {} stylesheets in {}",
            report.pages,
            report.sheets,
            dir.display()
        )
        .ok();
        0
    } else {
        writeln!(
            err,
            "{} problem(s) in {}",
            report.problems.len(),
            dir.display()
        )
        .ok();
        1
    }
}

/// Prints the address when the server is ready, then serves until the process is stopped. Exits 2
/// when the folder is not one, and 1 when the port cannot be listened on.
fn serve(
    dir: &Path,
    bind: IpAddr,
    port: u16,
    reload: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let Ok(design) = Design::open(dir) else {
        writeln!(err, "error: {} is not a folder", dir.display()).ok();
        return 2;
    };
    let too_big = reload && crate::watch::scan(design.root(), crate::watch::MAX_FILES).truncated;
    match Server::bind_addr(design, bind, port) {
        Ok(server) => {
            if too_big {
                writeln!(
                    err,
                    "warning: {} holds more than {} files, so a change to the files after the first {} \
                     (in path order, files before folders) does not update open pages",
                    dir.display(),
                    crate::watch::MAX_FILES,
                    crate::watch::MAX_FILES
                )
                .ok();
            }
            writeln!(out, "{}", server.address()).ok();
            out.flush().ok();
            server.reload(reload).serve();
            0
        }
        Err(error) => {
            writeln!(
                err,
                "error: could not serve {} on {} ({error})",
                dir.display(),
                SocketAddr::from((bind, port))
            )
            .ok();
            1
        }
    }
}

fn comments(command: CommentsCommand, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let dir = match &command {
        CommentsCommand::List { dir, .. }
        | CommentsCommand::Reply { dir, .. }
        | CommentsCommand::Resolve { dir, .. }
        | CommentsCommand::Reopen { dir, .. }
        | CommentsCommand::Prune { dir, .. }
        | CommentsCommand::Check { dir } => dir.clone(),
    };
    let Ok(design) = Design::open(&dir) else {
        writeln!(err, "error: {} is not a folder", dir.display()).ok();
        return 2;
    };
    match command {
        CommentsCommand::List {
            all, board, json, ..
        } => list(&design, &dir, all, board.as_deref(), json, out, err),
        CommentsCommand::Reply {
            product,
            board,
            id,
            text,
            ..
        } => change(
            &design,
            &product,
            &board,
            id,
            Change::Reply(&text),
            out,
            err,
        ),
        CommentsCommand::Resolve {
            product,
            board,
            id,
            note,
            ..
        } => {
            let note = note.as_deref();
            change(
                &design,
                &product,
                &board,
                id,
                Change::Status(Status::Resolved, note),
                out,
                err,
            )
        }
        CommentsCommand::Reopen {
            product,
            board,
            id,
            note,
            ..
        } => {
            let note = note.as_deref();
            change(
                &design,
                &product,
                &board,
                id,
                Change::Status(Status::Open, note),
                out,
                err,
            )
        }
        CommentsCommand::Prune { board, dry_run, .. } => {
            prune(&design, &dir, board.as_deref(), dry_run, out, err)
        }
        CommentsCommand::Check { .. } => run_check(&design, &dir, out, err),
    }
}

enum Change<'a> {
    Reply(&'a str),
    Status(Status, Option<&'a str>),
}

fn change(
    design: &Design,
    product: &str,
    board: &str,
    id: i64,
    change: Change,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let outcome = (|| -> Result<(Place, Op, crate::store::Changed), StoreError> {
        let place = design.place(&ProductName::parse(product)?, &BoardName::parse(board)?)?;
        let id = crate::comments::CommentId::new(id)?;
        let op = match change {
            Change::Reply(text) => Op::Reply {
                id,
                by: Author::Agent,
                text: Text::parse(text.trim())?,
            },
            Change::Status(to, note) => Op::SetStatus {
                id,
                to,
                by: Author::Agent,
                note: match note.map(str::trim) {
                    None | Some("") => None,
                    Some(text) => Some(Text::parse(text)?),
                },
            },
        };
        let changed = store::update(&place, op.clone(), Stamp::now())?;
        Ok((place, op, changed))
    })();
    let (place, op, changed) = match outcome {
        Ok(done) => done,
        Err(error) => {
            writeln!(err, "error: {}", store_message(&error)).ok();
            return 1;
        }
    };
    let label = |id| format!("comment {id} on {}/{}", place.product, place.board);
    let line = match (&op, changed.is_change()) {
        (Op::Reply { id, .. }, _) => format!("Replied to {}.", label(id)),
        (
            Op::SetStatus {
                id,
                to: Status::Resolved,
                ..
            },
            true,
        ) => format!("Resolved {}.", label(id)),
        (
            Op::SetStatus {
                id,
                to: Status::Open,
                ..
            },
            true,
        ) => format!("Reopened {}.", label(id)),
        (Op::SetStatus { id, to, .. }, false) => format!(
            "Nothing changed: {} is already {to}. Use `reply` to add to it.",
            label(id)
        ),
        _ => "Done.".to_owned(),
    };
    writeln!(out, "{line}").ok();
    0
}

fn store_message(error: &StoreError) -> String {
    match error {
        StoreError::Refused(refusal) => refusal.to_string(),
        StoreError::Broken(broken) => format!(
            "the comment file is broken, so nothing was changed ({broken}). \
             `unbuilt comments check DIR` lists every problem"
        ),
        StoreError::Io(io) => format!("the comment file could not be read or written ({io})"),
    }
}

fn run_check(design: &Design, dir: &Path, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let report = match check(design) {
        Ok(report) => report,
        Err(error) => {
            writeln!(err, "error: {} could not be read ({error})", dir.display()).ok();
            return 1;
        }
    };
    for problem in &report.problems {
        writeln!(err, "{problem}").ok();
    }
    for warning in &report.warnings {
        writeln!(
            err,
            "{}:{}: [{TAG}] warning: {}",
            warning.file, warning.line, warning.message
        )
        .ok();
    }
    if report.problems.is_empty() {
        let warned = match report.warnings.len() {
            0 => String::new(),
            1 => ", 1 warning".to_owned(),
            n => format!(", {n} warnings"),
        };
        writeln!(
            out,
            "ok: {} comments in {} files in {}{warned}",
            report.comments,
            report.files,
            dir.display()
        )
        .ok();
        0
    } else {
        writeln!(
            err,
            "{} problem(s) in the comments of {}",
            report.problems.len(),
            dir.display()
        )
        .ok();
        1
    }
}

/// One comment of a board, as `--json` prints it: the comment's own keys, after where it is.
#[derive(Serialize)]
struct Listed<'a> {
    product: &'a str,
    board: &'a str,
    link: String,
    /// Where the element under a pin on a screen is in the screen's source, or `null` for a pin on
    /// the board.
    source: Option<Source>,
    #[serde(flatten)]
    comment: &'a Comment,
}

/// The answer of the resolver as `--json` prints it.
#[derive(Serialize)]
#[serde(untagged)]
enum Source {
    Found {
        file: String,
        line: usize,
        column: usize,
        /// `at_its_place`, `shifted`, `by_text` or `reworded`.
        how: &'static str,
        /// Words for what is not sure, or `null` when the element is at its place.
        note: Option<String>,
    },
    NotFound {
        error: String,
    },
}

impl Source {
    fn of(resolved: &Result<Resolved, Unresolved>) -> Option<Source> {
        match resolved {
            Ok(found) => Some(Source::found(found)),
            Err(Unresolved::OnTheBoard) => None,
            Err(other) => Some(Source::not_found(other)),
        }
    }

    fn found(found: &Resolved) -> Source {
        Source::Found {
            file: found.file.clone(),
            line: found.line,
            column: found.column,
            how: match found.how {
                How::AtItsPlace => "at_its_place",
                How::Shifted { .. } => "shifted",
                How::ByText { .. } => "by_text",
                How::Reworded => "reworded",
            },
            note: how_note(found.how),
        }
    }

    fn not_found(why: &Unresolved) -> Source {
        Source::NotFound {
            error: why.to_string(),
        }
    }
}

/// What to say next to an element that was found, or nothing when it is where the pin put it.
fn how_note(how: How) -> Option<String> {
    (how != How::AtItsPlace).then(|| how.to_string())
}

/// The comment files that `--board` keeps, or all of them, in path order. A refusal is printed
/// already, and the `Err` is the exit code.
fn selected_files(
    design: &Design,
    dir: &Path,
    only: Option<&str>,
    err: &mut dyn Write,
) -> Result<Vec<Found>, u8> {
    let only = match only.map(BoardName::parse).transpose() {
        Ok(only) => only,
        Err(refusal) => {
            writeln!(err, "error: {refusal}").ok();
            return Err(1);
        }
    };
    let files = match design.comment_files() {
        Ok(files) => files,
        Err(error) => {
            writeln!(err, "error: {} could not be read ({error})", dir.display()).ok();
            return Err(1);
        }
    };
    Ok(files
        .into_iter()
        .filter(|file| only.as_ref().is_none_or(|only| only.as_str() == file.board))
        .collect())
}

fn list(
    design: &Design,
    dir: &Path,
    all: bool,
    only: Option<&str>,
    json: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let files = match selected_files(design, dir, only, err) {
        Ok(files) => files,
        Err(code) => return code,
    };
    let mut found: Vec<(ProductName, BoardName, Vec<Comment>)> = Vec::new();
    let mut failed = false;
    for file in files {
        let shown = format!("{}/comments/{}.jsonl", file.product, file.board);
        let read = (|| -> Result<_, StoreError> {
            let product = ProductName::parse(&file.product)?;
            let board = BoardName::parse(&file.board)?;
            let place = design.place(&product, &board)?;
            Ok((product, board, store::read(&place)?.comments))
        })();
        match read {
            Ok(entry) => found.push(entry),
            Err(StoreError::Broken(broken)) => {
                failed = true;
                for problem in broken.0 {
                    writeln!(err, "{shown}:{}: {}", problem.line, problem.message).ok();
                }
            }
            Err(error) => {
                failed = true;
                writeln!(err, "{shown}:1: {}", store_message(&error)).ok();
            }
        }
    }
    let shown: Vec<(&ProductName, &BoardName, &Comment)> = found
        .iter()
        .flat_map(|(p, b, comments)| comments.iter().map(move |c| (p, b, c)))
        .filter(|(_, _, c)| all || c.status == Status::Open)
        .collect();
    let sources: Vec<Result<Resolved, Unresolved>> = shown
        .iter()
        .map(|(p, _, comment)| resolve_comment(design, p, comment))
        .collect();
    if json {
        let listed: Vec<Listed> = shown
            .iter()
            .zip(&sources)
            .map(|((p, b, comment), source)| Listed {
                product: p.as_str(),
                board: b.as_str(),
                link: link(p, b, comment),
                source: Source::of(source),
                comment,
            })
            .collect();
        match serde_json::to_string_pretty(&listed) {
            Ok(text) => writeln!(out, "{text}").ok(),
            Err(_) => return 1,
        };
    } else if shown.is_empty() {
        let resolved = found
            .iter()
            .flat_map(|(_, _, comments)| comments)
            .filter(|c| c.status == Status::Resolved)
            .count();
        let hint = if resolved > 0 {
            format!(" {resolved} resolved. Add --all to list them.")
        } else {
            String::new()
        };
        writeln!(out, "No open comments (in {}).{hint}", dir.display()).ok();
    } else {
        let boards = {
            let mut names: Vec<_> = shown.iter().map(|(p, b, _)| (p, b)).collect();
            names.dedup();
            names.len()
        };
        let kind = if all { "comment" } else { "open comment" };
        writeln!(
            out,
            "{} {kind}{} on {boards} board{}. Paths are from the folder you run this in.",
            shown.len(),
            plural(shown.len()),
            plural(boards)
        )
        .ok();
        for ((product, board, comment), source) in shown.iter().zip(&sources) {
            writeln!(out, "\n{}", describe(dir, product, board, comment, source)).ok();
        }
        let tool = tool_command();
        let folder = quote(&dir.display().to_string());
        writeln!(
            out,
            "\nAnswer one:  {tool} comments reply {folder} PRODUCT BOARD ID TEXT\n\
             Close one:   {tool} comments resolve {folder} PRODUCT BOARD ID --note TEXT"
        )
        .ok();
    }
    u8::from(failed)
}

/// Removes the resolved comments of every selected file, and says so with a line for each file
/// that changed. Every file is read before one is written, so a file that cannot be pruned stops
/// the run with nothing changed. A write that fails later leaves the files before it pruned, and
/// a second run does the rest.
fn prune(
    design: &Design,
    dir: &Path,
    only: Option<&str>,
    dry_run: bool,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> u8 {
    let files = match selected_files(design, dir, only, err) {
        Ok(files) => files,
        Err(code) => return code,
    };
    let read = match read_all(design, &files) {
        Ok(read) => read,
        Err(problems) => {
            for problem in &problems {
                writeln!(err, "{problem}").ok();
            }
            writeln!(
                err,
                "{} problem(s) in the comments of {}",
                problems.len(),
                dir.display()
            )
            .ok();
            writeln!(
                err,
                "error: nothing was removed. `unbuilt comments check DIR` lists every problem"
            )
            .ok();
            return 1;
        }
    };

    let (mut removed, mut staying, mut changed_files) = (0, 0, 0);
    for (place, before) in read {
        let label = format!("{}/{}", place.product, place.board);
        let done = if dry_run {
            apply(before.clone(), Op::Prune, Stamp::now())
                .map(|after| Changed { before, after })
                .map_err(StoreError::from)
        } else {
            store::prune(&place)
        };
        let changed = match done {
            Ok(changed) => changed,
            Err(error) => {
                writeln!(err, "error: {label}: {}", store_message(&error)).ok();
                return 1;
            }
        };
        let (gone, stays) = (
            changed.before.comments.len() - changed.after.comments.len(),
            changed.after.comments.len(),
        );
        staying += stays;
        if gone == 0 {
            continue;
        }
        removed += gone;
        changed_files += 1;
        let (verb, file_gone) = if dry_run {
            ("Would remove", "the file would be removed")
        } else {
            ("Removed", "the file is removed")
        };
        let then = if stays == 0 {
            format!(", so {file_gone}")
        } else {
            String::new()
        };
        writeln!(
            out,
            "{verb} {} from {label}. {}{then}.",
            resolved(gone),
            stay_words(stays, dry_run)
        )
        .ok();
    }
    if changed_files == 0 {
        writeln!(
            out,
            "Nothing to remove: no resolved comment (in {}).",
            dir.display()
        )
        .ok();
    } else if dry_run {
        writeln!(
            out,
            "Would remove {} from {changed_files} file{}. {}. Nothing was written.",
            resolved(removed),
            plural(changed_files),
            stay_words(staying, true)
        )
        .ok();
    } else {
        writeln!(
            out,
            "Removed {} from {changed_files} file{}. {}.",
            resolved(removed),
            plural(changed_files),
            stay_words(staying, false)
        )
        .ok();
    }
    0
}

/// Every selected file with its comments, or the problems of the files that cannot be pruned, as
/// `check` words them.
fn read_all(design: &Design, files: &[Found]) -> Result<Vec<(Place, CommentFile)>, Vec<Problem>> {
    let mut read = Vec::new();
    let mut problems = Vec::new();
    for found in files {
        let file = format!("{}/comments/{}.jsonl", found.product, found.board);
        let problem = |line, message| Problem {
            file: file.clone(),
            line,
            message,
        };
        match locate(design, found) {
            Err(message) => problems.push(problem(1, message)),
            Ok(place) => match store::read(&place) {
                Ok(content) => read.push((place, content)),
                Err(StoreError::Broken(broken)) => problems.extend(
                    broken
                        .0
                        .into_iter()
                        .map(|line| problem(line.line, line.message)),
                ),
                Err(_) => problems.push(problem(1, "the file cannot be read".to_owned())),
            },
        }
    }
    if problems.is_empty() {
        Ok(read)
    } else {
        Err(problems)
    }
}

fn resolved(count: usize) -> String {
    format!("{count} resolved comment{}", plural(count))
}

/// "None stay", "1 comment stays" or "2 comments would stay".
fn stay_words(count: usize, would: bool) -> String {
    let who = match count {
        0 => "None".to_owned(),
        count => format!("{count} comment{}", plural(count)),
    };
    let verb = match (would, count == 1) {
        (true, _) => "would stay",
        (false, true) => "stays",
        (false, false) => "stay",
    };
    format!("{who} {verb}")
}

fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

fn link(product: &ProductName, board: &BoardName, comment: &Comment) -> String {
    format!("{product}/boards/{board}.html#comment-{}", comment.id)
}

/// A path under the design folder as the person gave the folder, so that it opens from where they
/// stand.
fn shown_path(dir: &Path, parts: &[&str]) -> String {
    let mut path = if dir == Path::new(".") {
        PathBuf::new()
    } else {
        dir.to_path_buf()
    };
    path.extend(parts);
    path.display().to_string()
}

/// One comment in words that need no other file to be understood.
fn describe(
    dir: &Path,
    product: &ProductName,
    board: &BoardName,
    comment: &Comment,
    source: &Result<Resolved, Unresolved>,
) -> String {
    let point = comment.pin.point();
    let mut rows: Vec<(&str, String)> = vec![
        ("place", link(product, board, comment)),
        (
            "board file",
            shown_path(dir, &[product.as_str(), "boards", &format!("{board}.html")]),
        ),
        ("flow", comment.flow.to_string()),
    ];
    match &comment.pin {
        Pin::Screen {
            screen,
            width,
            theme,
            ..
        } => {
            rows.push((
                "screen file",
                shown_path(dir, &[product.as_str(), "screens", screen.as_str()]),
            ));
            rows.push(("frame", format!("{} px wide, {theme} theme", width.get())));
            rows.push((
                "point",
                format!(
                    "x {}, y {}, inside the screen, in its own CSS pixels",
                    point.x, point.y
                ),
            ));
        }
        Pin::Board { .. } => {
            rows.push((
                "screen file",
                "none, the pin is on the board and not on a screen".to_owned(),
            ));
            rows.push((
                "point",
                format!(
                    "x {}, y {}, from the top-left corner of the state's box, in the canvas's \
                     layout pixels",
                    point.x, point.y
                ),
            ));
        }
    }
    if !comment.target.as_str().is_empty() || !comment.target_text.as_str().is_empty() {
        rows.push(("target", comment.target.as_str().to_owned()));
        rows.push(("target text", comment.target_text.as_str().to_owned()));
    }
    let mut note = None;
    match source {
        Ok(found) => {
            let path = shown_path(dir, &found.file.split('/').collect::<Vec<_>>());
            rows.push((
                "element at",
                format!("{path}:{}:{}", found.line, found.column),
            ));
            note = how_note(found.how);
        }
        Err(Unresolved::OnTheBoard) => {}
        Err(other) => rows.push(("element at", format!("not found: {other}"))),
    }
    rows.push(("written", comment.at.to_string()));
    let mut lines = vec![format!(
        "{product}/{board}  comment {}  {}",
        comment.id, comment.status
    )];
    for (label, value) in &rows {
        lines.push(format!("  {:<13}{value}", format!("{label}:")));
        if *label == "element at"
            && let Some(note) = note.take()
        {
            lines.push(format!("  {:<13}{note}", ""));
        }
    }
    lines.push("  comment:".to_owned());
    lines.extend(
        comment
            .text
            .as_str()
            .split('\n')
            .map(|l| format!("    {l}")),
    );
    if !comment.replies.is_empty() {
        lines.push("  replies:".to_owned());
        for reply in &comment.replies {
            let mut text = reply.text.as_str().split('\n');
            lines.push(format!(
                "    {} {}: {}",
                reply.at,
                reply.by,
                text.next().unwrap_or_default()
            ));
            lines.extend(text.map(|l| format!("      {l}")));
        }
    }
    lines.join("\n")
}

/// Prints the element that the reviewer selected, with where it is in its screen's source. Exits 0
/// when the server answered, with a selection or with none, 1 when it could not be asked, and 2
/// when the folder is not one.
fn selected(dir: &Path, port: u16, json: bool, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let Ok(design) = Design::open(dir) else {
        writeln!(err, "error: {} is not a folder", dir.display()).ok();
        return 2;
    };
    let chosen = match selection::ask(&design, port) {
        Ok(chosen) => chosen,
        Err(error) => {
            writeln!(err, "error: {}", ask_message(&error, dir, port)).ok();
            return 1;
        }
    };
    match (chosen, json) {
        (None, true) => {
            writeln!(out, "null").ok();
        }
        (None, false) => {
            writeln!(
                out,
                "Nothing is selected on 127.0.0.1:{port}. A reviewer selects an element by \
                 clicking it on a board."
            )
            .ok();
        }
        (Some(chosen), true) => match serde_json::to_string_pretty(&Printed::of(dir, &chosen)) {
            Ok(text) => {
                writeln!(out, "{text}").ok();
            }
            Err(_) => return 1,
        },
        (Some(chosen), false) => {
            writeln!(out, "{}", describe_chosen(dir, &chosen)).ok();
        }
    }
    0
}

/// Why the server could not be asked, and what to run.
fn ask_message(error: &AskError, dir: &Path, port: u16) -> String {
    let serve = format!(
        "{} serve {} {port}",
        tool_command(),
        quote(&dir.display().to_string())
    );
    match error {
        AskError::NoServer { .. } => format!(
            "{error}. Start the server with `{serve}`, open a board, and select an element."
        ),
        AskError::NotUnbuilt { .. } => format!(
            "{error}. Start the server of this folder with `{serve}`, or give the port of the one \
             that runs."
        ),
        AskError::OtherFolder { .. } => format!(
            "{error}. Start the server of this folder with `{serve}`, or give the port of the one \
             that serves it."
        ),
    }
}

/// The selection as `--json` prints it: the selection's own keys, then where its files are, where
/// the element is, and its markup.
#[derive(Serialize)]
struct Printed<'a> {
    #[serde(flatten)]
    selection: &'a Selection,
    /// Paths from the folder the command runs in. `source.file` is from the design folder, as in
    /// the comment listing.
    board_file: String,
    screen_file: String,
    source: Source,
    /// `null` when the element could not be found.
    markup: Option<Markup<'a>>,
}

#[derive(Serialize)]
struct Markup<'a> {
    /// The first lines of the element's markup, as the file writes it.
    text: &'a str,
    first_line: usize,
    last_line: usize,
    /// How many lines after `text` are left out.
    omitted_lines: usize,
}

impl<'a> Printed<'a> {
    fn of(dir: &Path, chosen: &'a Chosen) -> Printed<'a> {
        let s = &chosen.selection;
        let (source, markup) = match &chosen.element {
            Ok(found) => {
                let excerpt = found.excerpt(MARKUP_LINES);
                (
                    Source::found(found),
                    Some(Markup {
                        text: excerpt.text,
                        first_line: found.line,
                        last_line: found.end_line(),
                        omitted_lines: excerpt.omitted,
                    }),
                )
            }
            Err(why) => (Source::not_found(why), None),
        };
        Printed {
            selection: s,
            board_file: board_file(dir, s),
            screen_file: screen_file(dir, s),
            source,
            markup,
        }
    }
}

fn board_file(dir: &Path, s: &Selection) -> String {
    shown_path(
        dir,
        &[s.product.as_str(), "boards", &format!("{}.html", s.board)],
    )
}

fn screen_file(dir: &Path, s: &Selection) -> String {
    shown_path(dir, &[s.product.as_str(), "screens", s.screen.as_str()])
}

/// The selection in words that need no other file to be understood, in the rows of the comment
/// listing, with the element's markup under them.
fn describe_chosen(dir: &Path, chosen: &Chosen) -> String {
    let s = &chosen.selection;
    let mut rows: Vec<(&str, String)> = vec![
        ("board file", board_file(dir, s)),
        ("flow", s.flow.to_string()),
        ("screen file", screen_file(dir, s)),
        (
            "frame",
            format!("{} px wide, {} theme", s.width.get(), s.theme),
        ),
        ("target", s.target.as_str().to_owned()),
    ];
    if !s.target_text.as_str().is_empty() {
        rows.push(("target text", s.target_text.as_str().to_owned()));
    }
    if let Some(place) = s.nth {
        rows.push((
            "which",
            format!(
                "number {} of the {} elements that the target matches",
                place.nth(),
                place.of()
            ),
        ));
    }
    let mut note = None;
    match &chosen.element {
        Ok(found) => {
            let path = shown_path(dir, &found.file.split('/').collect::<Vec<_>>());
            rows.push((
                "element at",
                format!("{path}:{}:{}", found.line, found.column),
            ));
            note = how_note(found.how);
        }
        Err(other) => rows.push(("element at", format!("not found: {other}"))),
    }
    let mut lines = vec![format!("{}/{}  selected element", s.product, s.board)];
    for (label, value) in &rows {
        lines.push(format!("  {:<13}{value}", format!("{label}:")));
        if *label == "element at"
            && let Some(note) = note.take()
        {
            lines.push(format!("  {:<13}{note}", ""));
        }
    }
    if let Ok(found) = &chosen.element {
        let excerpt = found.excerpt(MARKUP_LINES);
        lines.push("  markup:".to_owned());
        lines.extend(excerpt.text.split('\n').map(|l| format!("    {l}")));
        if excerpt.omitted > 0 {
            lines.push(format!(
                "    [cut: {} more line{} down to line {} of the file]",
                excerpt.omitted,
                plural(excerpt.omitted),
                found.end_line()
            ));
        }
    }
    lines.join("\n")
}

/// How to run this program again from where the person stands: its own path, from the folder they
/// are in when it is below it.
fn tool_command() -> String {
    let Ok(exe) = std::env::current_exe() else {
        return "unbuilt".to_owned();
    };
    let shown = std::env::current_dir()
        .ok()
        .and_then(|cwd| exe.strip_prefix(cwd).ok().map(Path::to_path_buf))
        .unwrap_or(exe);
    quote(&shown.display().to_string())
}

/// A word for a shell: left as it is when it needs no quotes.
fn quote(word: &str) -> String {
    let plain = !word.is_empty()
        && word
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'.' | b'_' | b'-' | b'+'));
    if plain {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', r"'\''"))
    }
}
