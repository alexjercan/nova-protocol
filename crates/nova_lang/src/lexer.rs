//! Tokenizer for `.nova` source files with exact line/column spans.

use std::fmt;

/// Byte and line/column location inside a `.nova` source file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Span {
    /// 1-based line number.
    pub line: u32,
    /// 1-based column number (UTF-8 scalar offset within the line).
    pub col: u32,
    /// Byte offset in the source buffer.
    pub offset: usize,
    /// Byte length of the token.
    pub len: usize,
}

impl fmt::Display for Span {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.line, self.col)
    }
}

/// A single lexical token produced by [`tokenize`].
#[derive(Clone, Debug, PartialEq)]
pub struct Token {
    /// The token variant and payload.
    pub kind: TokenKind,
    /// Source span of the token.
    pub span: Span,
}

/// All lexical token kinds of the `.nova` language.
#[derive(Clone, Debug, PartialEq)]
pub enum TokenKind {
    /// Plain identifier (`item`, `mass_g`, `delivery`, `adv`, `x`, `OnStart`).
    Ident(String),
    /// Slash-namespaced identifier (`base/iron_plate`, `frontier/ion_thruster`).
    SlashId(String),
    /// Namespace wildcard pattern (`frontier/*`).
    NamespaceWildcard(String),
    /// String literal (`"Iron Ore"`).
    Str(String),
    /// Integer literal (`12`, `100000`).
    Int(i64),
    /// Floating-point literal (`0.5`, `120.0`).
    Float(f64),
    /// Duration literal in seconds (`6s`, `15.5s`).
    DurationSecs(f64),
    /// Percentage literal (`15%`, `10%` — stored as raw percent value, e.g. `15.0`).
    Percent(f64),
    /// `{`
    LBrace,
    /// `}`
    RBrace,
    /// `[`
    LBracket,
    /// `]`
    RBracket,
    /// `(`
    LParen,
    /// `)`
    RParen,
    /// `,`
    Comma,
    /// `=`
    Eq,
    /// `==`
    EqEq,
    /// `!=`
    BangEq,
    /// `<=`
    Le,
    /// `>=`
    Ge,
    /// `<`
    Lt,
    /// `>`
    Gt,
    /// `..`
    DotDot,
    /// `.`
    Dot,
    /// `->`
    Arrow,
    /// `+`
    Plus,
    /// `-`
    Minus,
    /// `*`
    Star,
    /// `/`
    Slash,
    /// `^`
    Caret,
    /// End of file.
    Eof,
}

/// Lexical error with source location.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LexError {
    /// Location where lexing failed.
    pub span: Span,
    /// Human-readable error message.
    pub message: String,
}

impl fmt::Display for LexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "lex error at {}: {}", self.span, self.message)
    }
}

impl std::error::Error for LexError {}

/// Tokenizes a `.nova` source string into a stream ending with [`TokenKind::Eof`].
pub fn tokenize(src: &str) -> Result<Vec<Token>, LexError> {
    let bytes = src.as_bytes();
    let mut tokens = Vec::new();
    let mut i = 0usize;
    let mut line = 1u32;
    let mut col = 1u32;

    while i < bytes.len() {
        let b = bytes[i];

        // Whitespace
        if b == b' ' || b == b'\t' || b == b'\r' {
            i += 1;
            col += 1;
            continue;
        }
        if b == b'\n' {
            i += 1;
            line += 1;
            col = 1;
            continue;
        }

        // Line comments: `// ...`
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
                col += 1;
            }
            continue;
        }

        if bytes[i..].starts_with(b"/*") {
            let start = Span {
                line,
                col,
                offset: i,
                len: 2,
            };
            i += 2;
            col += 2;
            let mut depth = 1;
            while depth > 0 && i < bytes.len() {
                if bytes[i..].starts_with(b"/*") {
                    depth += 1;
                    i += 2;
                    col += 2;
                } else if bytes[i..].starts_with(b"*/") {
                    depth -= 1;
                    i += 2;
                    col += 2;
                } else if bytes[i] == b'\n' {
                    i += 1;
                    line += 1;
                    col = 1;
                } else {
                    i += src[i..].chars().next().unwrap().len_utf8();
                    col += 1;
                }
            }
            if depth != 0 {
                return Err(LexError {
                    span: start,
                    message: "unterminated block comment".into(),
                });
            }
            continue;
        }

        let start = i;
        let start_col = col;

        // String literals
        if b == b'"' {
            i += 1;
            col += 1;
            let mut out = String::new();
            let mut closed = false;
            while i < bytes.len() {
                let ch = src[i..].chars().next().unwrap();
                i += ch.len_utf8();
                col += 1;
                if ch == '"' {
                    closed = true;
                    break;
                }
                if ch == '\n' {
                    return Err(LexError {
                        span: Span {
                            line,
                            col: start_col,
                            offset: start,
                            len: i - start,
                        },
                        message: "unterminated string literal".to_string(),
                    });
                }
                if ch == '\\' {
                    if i >= bytes.len() {
                        break;
                    }
                    let esc = src[i..].chars().next().unwrap();
                    i += esc.len_utf8();
                    col += 1;
                    match esc {
                        'n' => out.push('\n'),
                        'r' => out.push('\r'),
                        't' => out.push('\t'),
                        '"' => out.push('"'),
                        '\\' => out.push('\\'),
                        other => {
                            return Err(LexError {
                                span: Span {
                                    line,
                                    col,
                                    offset: i - esc.len_utf8(),
                                    len: esc.len_utf8(),
                                },
                                message: format!("unknown string escape `\\{other}`"),
                            });
                        }
                    }
                } else {
                    out.push(ch);
                }
            }
            if !closed {
                return Err(LexError {
                    span: Span {
                        line,
                        col: start_col,
                        offset: start,
                        len: i - start,
                    },
                    message: "unterminated string literal".to_string(),
                });
            }
            tokens.push(Token {
                kind: TokenKind::Str(out),
                span: Span {
                    line,
                    col: start_col,
                    offset: start,
                    len: i - start,
                },
            });
            continue;
        }

        // Numbers (including optional decimal point, underscores, duration `s`, or percent `%`)
        if b.is_ascii_digit() {
            let mut is_float = false;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                i += 1;
                col += 1;
            }
            // Only consume `.` as decimal if NOT `..` (range operator) and followed by digit
            if i + 1 < bytes.len() && bytes[i] == b'.' && bytes[i + 1].is_ascii_digit() {
                is_float = true;
                i += 1;
                col += 1;
                while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                    i += 1;
                    col += 1;
                }
            }
            let num_str = src[start..i].replace('_', "");
            // Check unit suffix: `s` (duration) or `%` (percent)
            if i < bytes.len() && bytes[i] == b's' && !is_ident_cont_at(bytes, i + 1) {
                i += 1;
                col += 1;
                let v: f64 = num_str.parse().map_err(|_| LexError {
                    span: Span {
                        line,
                        col: start_col,
                        offset: start,
                        len: i - start,
                    },
                    message: format!("invalid duration literal `{num_str}s`"),
                })?;
                tokens.push(Token {
                    kind: TokenKind::DurationSecs(v),
                    span: Span {
                        line,
                        col: start_col,
                        offset: start,
                        len: i - start,
                    },
                });
                continue;
            }
            if i < bytes.len() && bytes[i] == b'%' {
                i += 1;
                col += 1;
                let v: f64 = num_str.parse().map_err(|_| LexError {
                    span: Span {
                        line,
                        col: start_col,
                        offset: start,
                        len: i - start,
                    },
                    message: format!("invalid percent literal `{num_str}%`"),
                })?;
                tokens.push(Token {
                    kind: TokenKind::Percent(v),
                    span: Span {
                        line,
                        col: start_col,
                        offset: start,
                        len: i - start,
                    },
                });
                continue;
            }

            let kind = if is_float {
                let v: f64 = num_str.parse().map_err(|_| LexError {
                    span: Span {
                        line,
                        col: start_col,
                        offset: start,
                        len: i - start,
                    },
                    message: format!("invalid float literal `{num_str}`"),
                })?;
                TokenKind::Float(v)
            } else {
                let v: i64 = num_str.parse().map_err(|_| LexError {
                    span: Span {
                        line,
                        col: start_col,
                        offset: start,
                        len: i - start,
                    },
                    message: format!("invalid integer literal `{num_str}`"),
                })?;
                TokenKind::Int(v)
            };
            tokens.push(Token {
                kind,
                span: Span {
                    line,
                    col: start_col,
                    offset: start,
                    len: i - start,
                },
            });
            continue;
        }

        // Identifiers, slash IDs (`base/iron_plate`), and namespace wildcards (`frontier/*`)
        if is_ident_start(b) {
            while i < bytes.len() && is_ident_cont(bytes[i]) {
                i += 1;
                col += 1;
            }
            if i + 1 < bytes.len() && bytes[i] == b'/' {
                if bytes[i + 1] == b'*' {
                    let ns = src[start..i].to_string();
                    i += 2;
                    col += 2;
                    tokens.push(Token {
                        kind: TokenKind::NamespaceWildcard(ns),
                        span: Span {
                            line,
                            col: start_col,
                            offset: start,
                            len: i - start,
                        },
                    });
                    continue;
                }
                if is_ident_start(bytes[i + 1]) {
                    i += 1;
                    col += 1;
                    while i < bytes.len() && is_ident_cont(bytes[i]) {
                        i += 1;
                        col += 1;
                    }
                    tokens.push(Token {
                        kind: TokenKind::SlashId(src[start..i].to_string()),
                        span: Span {
                            line,
                            col: start_col,
                            offset: start,
                            len: i - start,
                        },
                    });
                    continue;
                }
            }
            tokens.push(Token {
                kind: TokenKind::Ident(src[start..i].to_string()),
                span: Span {
                    line,
                    col: start_col,
                    offset: start,
                    len: i - start,
                },
            });
            continue;
        }

        // Two-character punctuation
        if i + 1 < bytes.len() {
            let two = (b, bytes[i + 1]);
            let matched = match two {
                (b'=', b'=') => Some(TokenKind::EqEq),
                (b'!', b'=') => Some(TokenKind::BangEq),
                (b'<', b'=') => Some(TokenKind::Le),
                (b'>', b'=') => Some(TokenKind::Ge),
                (b'.', b'.') => Some(TokenKind::DotDot),
                (b'-', b'>') => Some(TokenKind::Arrow),
                _ => None,
            };
            if let Some(kind) = matched {
                i += 2;
                col += 2;
                tokens.push(Token {
                    kind,
                    span: Span {
                        line,
                        col: start_col,
                        offset: start,
                        len: 2,
                    },
                });
                continue;
            }
        }

        // Single-character punctuation
        let single = match b {
            b'{' => Some(TokenKind::LBrace),
            b'}' => Some(TokenKind::RBrace),
            b'[' => Some(TokenKind::LBracket),
            b']' => Some(TokenKind::RBracket),
            b'(' => Some(TokenKind::LParen),
            b')' => Some(TokenKind::RParen),
            b',' => Some(TokenKind::Comma),
            b'=' => Some(TokenKind::Eq),
            b'<' => Some(TokenKind::Lt),
            b'>' => Some(TokenKind::Gt),
            b'.' => Some(TokenKind::Dot),
            b'+' => Some(TokenKind::Plus),
            b'-' => Some(TokenKind::Minus),
            b'*' => Some(TokenKind::Star),
            b'/' => Some(TokenKind::Slash),
            b'^' => Some(TokenKind::Caret),
            _ => None,
        };
        if let Some(kind) = single {
            i += 1;
            col += 1;
            tokens.push(Token {
                kind,
                span: Span {
                    line,
                    col: start_col,
                    offset: start,
                    len: 1,
                },
            });
            continue;
        }

        let ch = src[i..].chars().next().unwrap();
        return Err(LexError {
            span: Span {
                line,
                col: start_col,
                offset: start,
                len: ch.len_utf8(),
            },
            message: format!("unexpected character `{ch}`"),
        });
    }

    tokens.push(Token {
        kind: TokenKind::Eof,
        span: Span {
            line,
            col,
            offset: i,
            len: 0,
        },
    });
    Ok(tokens)
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn is_ident_cont(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn is_ident_cont_at(bytes: &[u8], idx: usize) -> bool {
    idx < bytes.len() && is_ident_cont(bytes[idx])
}
