//! The instructions for a coding agent that works in a design folder, which `unbuilt guide`
//! prints. The binary embeds `assets/guide.md`, so the text matches the commands of the release
//! that prints it.

pub const TEXT: &str = include_str!("../assets/guide.md");

#[cfg(test)]
mod tests {
    use super::TEXT;
    use crate::cli::Cli;
    use crate::lint::problem::Rule;
    use clap::CommandFactory;

    /// Each command line the text tells an agent to run, as its words after `unbuilt`: an inline
    /// code span, or a line of a fenced `sh` block, that starts with `unbuilt `. A block in another
    /// language, such as the settings file, holds no command.
    fn command_lines(text: &str) -> Vec<Vec<&str>> {
        let mut found = Vec::new();
        let mut fence: Option<&str> = None;
        for line in text.lines() {
            if let Some(language) = line.trim_start().strip_prefix("```") {
                fence = match fence {
                    Some(_) => None,
                    None => Some(language.trim()),
                };
                continue;
            }
            let candidates: Vec<&str> = match fence {
                Some("sh") => vec![line.trim()],
                Some(_) => Vec::new(),
                None => line.split('`').skip(1).step_by(2).collect(),
            };
            for candidate in candidates {
                if let Some(rest) = candidate.strip_prefix("unbuilt ") {
                    found.push(rest.split_whitespace().collect());
                }
            }
        }
        found
    }

    /// The command a line names, as the path of its subcommands, or the path with the first word
    /// that is no subcommand where one was due.
    fn resolve(words: &[&str]) -> Result<String, String> {
        let root = Cli::command();
        let mut command = &root;
        let mut path: Vec<&str> = Vec::new();
        for word in words {
            if command.get_subcommands().next().is_none() || word.starts_with('-') {
                break;
            }
            path.push(word);
            match command.find_subcommand(word) {
                Some(sub) => command = sub,
                None => return Err(path.join(" ")),
            }
        }
        Ok(path.join(" "))
    }

    /// Every command that runs on its own, such as `check` and `comments list`.
    fn leaf_commands() -> Vec<String> {
        fn walk(command: &clap::Command, path: &str, found: &mut Vec<String>) {
            for sub in command.get_subcommands() {
                let name = format!("{path}{}", sub.get_name());
                if sub.get_subcommands().next().is_none() {
                    found.push(name);
                } else {
                    walk(sub, &format!("{name} "), found);
                }
            }
        }
        let mut found = Vec::new();
        walk(&Cli::command(), "", &mut found);
        found
    }

    fn missing_commands(text: &str) -> Vec<String> {
        let named: Vec<String> = command_lines(text)
            .iter()
            .filter_map(|words| resolve(words).ok())
            .collect();
        leaf_commands()
            .into_iter()
            .filter(|leaf| !named.contains(leaf))
            .collect()
    }

    fn unknown_commands(text: &str) -> Vec<String> {
        command_lines(text)
            .iter()
            .filter_map(|words| resolve(words).err())
            .collect()
    }

    /// Each word in brackets, as a problem line prints a rule, that is not a Markdown link.
    fn bracketed(text: &str) -> Vec<&str> {
        let mut found = Vec::new();
        let mut rest = text;
        while let Some(open) = rest.find('[') {
            rest = &rest[open + 1..];
            let Some(close) = rest.find(']') else { break };
            let word = &rest[..close];
            let is_word = word.starts_with(|c: char| c.is_ascii_lowercase())
                && word.chars().all(|c| c.is_ascii_lowercase() || c == '-');
            if is_word && !rest[close + 1..].starts_with('(') {
                found.push(word);
            }
        }
        found
    }

    fn missing_rules(text: &str) -> Vec<&'static str> {
        Rule::ALL
            .iter()
            .map(|rule| rule.name())
            .filter(|name| !text.contains(&format!("[{name}]")))
            .collect()
    }

    fn unknown_rules(text: &str) -> Vec<&str> {
        bracketed(text)
            .into_iter()
            .filter(|word| *word != crate::check::TAG)
            .filter(|word| Rule::ALL.iter().all(|rule| rule.name() != *word))
            .collect()
    }

    #[test]
    fn the_guide_names_every_command() {
        assert_eq!(missing_commands(TEXT), Vec::<String>::new());
    }

    #[test]
    fn the_guide_names_no_command_that_does_not_exist() {
        assert_eq!(unknown_commands(TEXT), Vec::<String>::new());
    }

    #[test]
    fn the_guide_names_every_rule_as_a_problem_line_prints_it() {
        assert_eq!(missing_rules(TEXT), Vec::<&str>::new());
    }

    #[test]
    fn the_guide_names_no_rule_that_does_not_exist() {
        assert_eq!(unknown_rules(TEXT), Vec::<&str>::new());
    }

    #[test]
    fn the_commands_are_read_from_code_and_walked_down_the_tree() {
        assert!(leaf_commands().contains(&"comments resolve".to_owned()));
        assert!(leaf_commands().contains(&"guide".to_owned()));
        let text = "Run `unbuilt check .`.\n\n```sh\nunbuilt comments tidy . --all\n```\n\
                    Generated by unbuilt from a source, and `unbuilt.toml` is a file.\n\
                    ```toml\nunbuilt = \"1.2.3\"\n```\n";
        assert_eq!(unknown_commands(text), ["comments tidy"]);
        assert!(missing_commands(text).contains(&"comments list".to_owned()));
        assert!(!missing_commands(text).contains(&"check".to_owned()));
        assert_eq!(unknown_commands("Run `unbuilt tidy DIR`."), ["tidy"]);
    }

    #[test]
    fn the_rules_are_read_from_brackets_that_are_no_link() {
        let text = "A line ends in [index] or [comment], see [the check](check.md), and \
                    `unbuilt comments list DIR [--all]` takes [PORT]. Then [stale].";
        assert_eq!(unknown_rules(text), ["stale"]);
        assert!(missing_rules(text).contains(&"board"));
        assert!(!missing_rules(text).contains(&"index"));
    }
}
