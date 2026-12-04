//! The tool of the design folder: it starts a product from an example, it writes the files that
//! come from a token source, it checks the pages and stylesheets of the folder against its rules,
//! it serves the folder to a browser and shows a change to it in the pages that are open, and it
//! keeps the review comments of its boards in files that git holds.

pub mod board;
pub mod check;
pub mod cli;
pub mod comments;
pub mod files;
pub mod folder;
pub mod generate;
pub mod guide;
pub mod html;
pub mod http;
pub mod init;
pub mod lines;
pub mod lint;
pub mod live;
pub mod names;
pub mod paths;
pub mod refusal;
pub mod release;
pub mod resolve;
pub mod selection;
pub mod server;
pub mod settings;
pub mod stamp;
pub mod store;
pub mod title;
pub mod watch;
