//! Which line a place in a text is on, found by a search and not by a count, so that a text with
//! many places to name stays quick. The column of a place is counted, so it is found only for a
//! place that a person is shown.

/// The byte offsets where the lines of a text start.
#[derive(Debug, Clone)]
pub struct Lines {
    starts: Vec<usize>,
}

impl Lines {
    pub fn new(text: &str) -> Lines {
        Lines {
            starts: std::iter::once(0)
                .chain(text.match_indices('\n').map(|(at, _)| at + 1))
                .collect(),
        }
    }

    /// The line, counted from 1, that the byte offset is on.
    pub fn line(&self, offset: usize) -> usize {
        self.starts.partition_point(|start| *start <= offset)
    }
}

/// The column, counted from 1 in characters, that the byte offset is at in its line. It counts
/// every character before the offset on that line, and a page may be one line, so finding it for
/// every tag of a page would read the page again for each tag.
pub fn column(text: &str, offset: usize) -> usize {
    text.get(..offset).map_or(1, |before| {
        let start = before.rfind('\n').map_or(0, |at| at + 1);
        before[start..].chars().count() + 1
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_counted_by_the_newlines_before_the_offset() {
        let lines = Lines::new("a\nb\n\nc");
        assert_eq!(lines.line(0), 1);
        assert_eq!(lines.line(1), 1);
        assert_eq!(lines.line(2), 2);
        assert_eq!(lines.line(5), 4);
        assert_eq!(lines.line(99), 4);
        assert_eq!(Lines::new("").line(0), 1);
    }

    #[test]
    fn a_column_counts_characters_from_the_start_of_the_line() {
        let text = "ab\n é<i>\n";
        assert_eq!(column(text, 0), 1);
        assert_eq!(column(text, 1), 2);
        assert_eq!(column(text, 3), 1);
        assert_eq!(column(text, text.find('<').unwrap()), 3);
    }
}
