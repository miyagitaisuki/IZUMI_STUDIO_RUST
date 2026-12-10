//! Just enough Python scanning for the architecture rules: which modules a file imports,
//! and whether each import runs unconditionally when the module is loaded.

/// One `import m` or `from m import a, b` statement. Relative imports are not reported.
#[derive(Debug, PartialEq, Eq)]
pub struct Import {
    pub module: String,
    /// Names after `from m import`; empty for `import m`.
    pub names: Vec<String>,
    pub line: usize,
    /// Not inside `def`, `class`, `try` or `if`: it runs whenever the module is imported.
    pub top_level: bool,
}

impl Import {
    /// The first dotted component, e.g. `os` for `os.path`.
    pub fn root(&self) -> &str {
        self.module.split('.').next().unwrap_or(&self.module)
    }
}

/// A logical line: comments gone, string bodies blanked, continuations joined.
struct Line {
    indent: usize,
    number: usize,
    code: String,
}

fn logical_lines(source: &str) -> Vec<Line> {
    let chars: Vec<char> = source.trim_start_matches('\u{feff}').chars().collect();
    let mut lines = Vec::new();
    let mut code = String::new();
    let (mut indent, mut depth, mut number, mut start) = (0_usize, 0_usize, 1_usize, 1_usize);
    let mut in_indent = true;
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        i += 1;
        if in_indent {
            match c {
                ' ' => indent += 1,
                '\t' => indent = (indent / 8 + 1) * 8,
                '\n' => {
                    indent = 0;
                    number += 1;
                }
                '\r' | '\u{c}' => {}
                '#' => i = end_of_line(&chars, i),
                _ => {
                    in_indent = false;
                    start = number;
                    i -= 1;
                }
            }
            continue;
        }
        match c {
            '#' => i = end_of_line(&chars, i),
            '"' | '\'' => {
                let (next, newlines) = skip_string(&chars, i, c);
                i = next;
                number += newlines;
                code.push_str("\"\"");
            }
            '\\' if matches!(chars.get(i), Some('\n' | '\r')) => {
                i = end_of_line(&chars, i) + 1;
                number += 1;
                code.push(' ');
            }
            '(' | '[' | '{' => {
                depth += 1;
                code.push(c);
            }
            ')' | ']' | '}' => {
                depth = depth.saturating_sub(1);
                code.push(c);
            }
            '\n' => {
                number += 1;
                if depth > 0 {
                    code.push(' ');
                } else {
                    lines.push(Line {
                        indent,
                        number: start,
                        code: std::mem::take(&mut code),
                    });
                    indent = 0;
                    in_indent = true;
                }
            }
            '\r' => {}
            _ => code.push(c),
        }
    }
    if !code.is_empty() {
        lines.push(Line {
            indent,
            number: start,
            code,
        });
    }
    lines
}

/// Index of the next `\n` at or after `from`, or the end of input.
fn end_of_line(chars: &[char], from: usize) -> usize {
    chars
        .iter()
        .skip(from)
        .position(|&c| c == '\n')
        .map_or(chars.len(), |p| from + p)
}

/// `from` is just past the opening quote. Returns the index past the closing quote and the
/// number of newlines inside. An unterminated single-quoted string stops at the newline.
fn skip_string(chars: &[char], from: usize, quote: char) -> (usize, usize) {
    let is_quote = |at: usize| chars.get(at) == Some(&quote);
    let triple = is_quote(from) && is_quote(from + 1);
    let mut i = if triple { from + 2 } else { from };
    let mut newlines = 0;
    while let Some(&c) = chars.get(i) {
        if c == '\\' {
            let skipped = if chars.get(i + 1) == Some(&'\r') {
                3
            } else {
                2
            };
            newlines += usize::from(chars.get(i + skipped - 1) == Some(&'\n'));
            i += skipped;
            continue;
        }
        if c == quote && (!triple || (is_quote(i + 1) && is_quote(i + 2))) {
            return (i + if triple { 3 } else { 1 }, newlines);
        }
        if c == '\n' {
            if !triple {
                return (i, newlines);
            }
            newlines += 1;
        }
        i += 1;
    }
    (i, newlines)
}

#[derive(Clone, Copy)]
enum Clause {
    /// `def`, `class`, `try`, `if` and their `elif`/`except`/`finally`: body is conditional.
    Guarding,
    /// `for`, `while`, `with`, `match`, `case`: body is as conditional as its surroundings.
    Inheriting,
    /// `else`: whatever the `if`/`try`/`for` it belongs to was.
    Else,
}

/// Splits a compound statement header from an inline body (`try: import x`).
fn header(code: &str) -> Option<(Clause, &str)> {
    let mut words = code.split(|c: char| !(c.is_alphanumeric() || c == '_'));
    let mut word = words.next()?;
    if word == "async" {
        word = words.find(|w| !w.is_empty())?;
    }
    let clause = match word {
        "def" | "class" | "try" | "if" | "elif" | "except" | "finally" => Clause::Guarding,
        "for" | "while" | "with" | "match" | "case" => Clause::Inheriting,
        "else" => Clause::Else,
        _ => return None,
    };
    let mut depth = 0_usize;
    let mut chars = code.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth = depth.saturating_sub(1),
            ':' if depth == 0 && chars.peek().is_none_or(|&(_, n)| n != '=') => {
                return Some((clause, &code[at + 1..]));
            }
            _ => {}
        }
    }
    None
}

fn after_keyword<'a>(statement: &'a str, keyword: &str) -> Option<&'a str> {
    statement
        .strip_prefix(keyword)
        .filter(|rest| rest.starts_with(|c: char| c.is_whitespace() || c == '('))
}

fn first_word(part: &str) -> Option<String> {
    part.split_whitespace().next().map(str::to_owned)
}

/// Splits `a.b import x, y` at the `import` keyword, not at a module such as `importlib`.
fn split_from(rest: &str) -> Option<(&str, &str)> {
    rest.match_indices("import").find_map(|(at, keyword)| {
        let module = rest.get(..at)?;
        let names = rest.get(at + keyword.len()..)?;
        let boundary = module.ends_with(char::is_whitespace)
            && names.starts_with(|c: char| c.is_whitespace() || c == '(');
        boundary.then_some((module, names))
    })
}

fn parse_statement(statement: &str, line: usize, top_level: bool, found: &mut Vec<Import>) {
    let statement = statement.trim();
    // Python 3.15 `lazy import`: `ast` reports it as an ordinary import, so do the same.
    let statement = after_keyword(statement, "lazy").map_or(statement, str::trim_start);
    let import = |module: String, names| Import {
        module,
        names,
        line,
        top_level,
    };
    if let Some(rest) = after_keyword(statement, "import") {
        found.extend(
            rest.split(',')
                .filter_map(first_word)
                .map(|module| import(module, Vec::new())),
        );
    } else if let Some((module, names)) = after_keyword(statement, "from").and_then(split_from) {
        let module = module.trim();
        if !module.starts_with('.') {
            let names = names
                .trim()
                .trim_matches(['(', ')'])
                .split(',')
                .filter_map(first_word)
                .collect();
            found.push(import(module.to_owned(), names));
        }
    }
}

/// Every absolute import in `source`, in file order.
pub fn imports(source: &str) -> Vec<Import> {
    let mut found = Vec::new();
    // Open blocks as (indent of the header, whether its body is conditional).
    let mut blocks: Vec<(usize, bool)> = Vec::new();
    for line in logical_lines(source) {
        let mut sibling = None;
        while let Some(&(indent, guarded)) = blocks.last() {
            if indent < line.indent {
                break;
            }
            if indent == line.indent {
                sibling = Some(guarded);
            }
            blocks.pop();
        }
        let inherited = blocks.last().is_some_and(|&(_, guarded)| guarded);
        let (guarded, body) = match header(&line.code) {
            Some((clause, body)) => {
                let guarded = match clause {
                    Clause::Guarding => true,
                    Clause::Inheriting => inherited,
                    Clause::Else => sibling.unwrap_or(inherited),
                };
                blocks.push((line.indent, guarded));
                (guarded, body)
            }
            None => (inherited, line.code.as_str()),
        };
        for statement in body.split(';') {
            parse_statement(statement, line.number, !guarded, &mut found);
        }
    }
    found
}
