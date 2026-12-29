//! A lesson's body as the handbook draws it: paragraphs and lists.
//!
//! The body is a small part of Markdown, so that a lesson and its page of the
//! manual can hold the same words: paragraphs, `- ` and `1. ` lists, `**bold**`
//! and `` `code` ``. This module splits the blocks and refuses all other
//! Markdown, for the lint to report. The styles inside a line stay in the text;
//! the widget that draws the words reads them.

/// One block of a lesson's body, in reading order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LessonBlock {
    /// A paragraph, its lines joined.
    Paragraph(String),
    /// The items of a `- ` list.
    Bullets(Vec<String>),
    /// The items of a `1. ` list. The number is the place in the list.
    Steps(Vec<String>),
}

/// Split `body` into its blocks. A blank line ends a block, and a list holds one
/// item per line.
///
/// # Errors
///
/// If the body holds Markdown the handbook does not draw, or a style that does
/// not close in its block. The message names the line, for the lint to print.
pub fn lesson_blocks(body: &str) -> Result<Vec<LessonBlock>, String> {
    let mut blocks = Vec::new();
    // The block that is still open: a blank line closes it.
    let mut open: Option<LessonBlock> = None;
    for line in body.lines() {
        if line.trim().is_empty() {
            blocks.extend(open.take());
            continue;
        }
        if let Some(what) = undrawn(line) {
            return Err(format!(
                "has {what}, which the handbook does not draw: {line:?}"
            ));
        }
        if let Some(item) = line.strip_prefix("- ") {
            match &mut open {
                Some(LessonBlock::Bullets(items)) => items.push(item.to_string()),
                _ => {
                    blocks.extend(open.take());
                    open = Some(LessonBlock::Bullets(vec![item.to_string()]));
                }
            }
        } else if let Some((number, step)) = numbered(line) {
            let place = match &mut open {
                Some(LessonBlock::Steps(steps)) => {
                    steps.push(step.to_string());
                    steps.len()
                }
                _ => {
                    blocks.extend(open.take());
                    open = Some(LessonBlock::Steps(vec![step.to_string()]));
                    1
                }
            };
            if number != place {
                return Err(format!(
                    "numbers step {place} of a list as {number}: {line:?}"
                ));
            }
        } else {
            match &mut open {
                Some(LessonBlock::Paragraph(words)) => {
                    words.push(' ');
                    words.push_str(line);
                }
                Some(_) => {
                    return Err(format!(
                        "goes on after a list with no blank line between: {line:?}"
                    ))
                }
                None => open = Some(LessonBlock::Paragraph(line.to_string())),
            }
        }
    }
    blocks.extend(open);

    for block in &blocks {
        let texts = match block {
            LessonBlock::Paragraph(words) => std::slice::from_ref(words),
            LessonBlock::Bullets(items) | LessonBlock::Steps(items) => items.as_slice(),
        };
        for text in texts {
            if let Some(what) = style_fault(text) {
                return Err(format!("has {what} in {text:?}"));
            }
        }
    }
    Ok(blocks)
}

/// What is wrong with the styles of one block's words: a mark that does not
/// close, a style in a style, or a style the handbook does not draw. A key token
/// and the words in backticks hold no marks.
fn style_fault(text: &str) -> Option<&'static str> {
    let (mut bold, mut code, mut token) = (false, false, false);
    let mut before = ' ';
    let mut letters = text.chars().peekable();
    while let Some(letter) = letters.next() {
        let after = letters.peek().copied().unwrap_or(' ');
        match letter {
            '`' if bold => return Some("a ` inside **"),
            '`' => code = !code,
            _ if code => {}
            '{' => token = true,
            '}' => token = false,
            _ if token => {}
            '*' if after == '*' => {
                letters.next();
                bold = !bold;
            }
            '*' => return Some("a single *, which the handbook does not draw"),
            '_' if !(before.is_alphanumeric() && after.is_alphanumeric()) => {
                return Some("a _ at the edge of a word, which the handbook does not draw")
            }
            _ => {}
        }
        before = letter;
    }
    if bold {
        Some("a ** with no partner")
    } else if code {
        Some("a ` with no partner")
    } else {
        None
    }
}

/// The Markdown on this line that the handbook does not draw.
fn undrawn(line: &str) -> Option<&'static str> {
    if line.starts_with(char::is_whitespace) {
        Some("an indented line")
    } else if line.starts_with('#') {
        Some("a heading")
    } else if line.starts_with('|') {
        Some("a table")
    } else if line.starts_with('>') {
        Some("a quote")
    } else if line.starts_with("```") {
        Some("a code block")
    } else if line.starts_with("* ") || line.starts_with("+ ") {
        Some("a list that does not start with `- `")
    } else if line.len() >= 3
        && ["-", "*", "_"]
            .iter()
            .any(|mark| line.replace(mark, "").is_empty())
    {
        Some("a line across the page")
    } else if line.contains("](") {
        Some("a link or a picture")
    } else {
        None
    }
}

/// The number and the words of a `1. ` list line.
fn numbered(line: &str) -> Option<(usize, &str)> {
    let (number, step) = line.split_once(". ")?;
    Some((number.parse().ok()?, step))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_splits_into_paragraphs_and_lists() {
        let body =
            "Do **this**\nfirst:\n\n1. Lock it.\n2. Press {key:dock_now}.\n\n- One\n- `_two *`\n\nDone.";
        assert_eq!(
            lesson_blocks(body),
            Ok(vec![
                LessonBlock::Paragraph("Do **this** first:".to_string()),
                LessonBlock::Steps(vec![
                    "Lock it.".to_string(),
                    "Press {key:dock_now}.".to_string()
                ]),
                LessonBlock::Bullets(vec!["One".to_string(), "`_two *`".to_string()]),
                LessonBlock::Paragraph("Done.".to_string()),
            ])
        );
    }

    #[test]
    fn markdown_the_handbook_does_not_draw_is_refused() {
        for body in [
            "# Title",
            "| a | b |",
            "> quote",
            "```",
            "* item",
            "- item\n  - nested",
            "See [the page](wiki/hud).",
            "- item\nmore",
            "1. one\n3. three",
            "An **open mark.",
            "- **open\n- close**",
            "An `open mark.",
            "Type **the `help` command** now.",
            "An *italic* word.",
            "An _italic_ word.",
            "one\n\n---\n\ntwo",
        ] {
            assert!(lesson_blocks(body).is_err(), "{body:?}");
        }
    }
}
