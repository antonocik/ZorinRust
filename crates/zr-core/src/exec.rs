//! Turning a `.desktop` `Exec=` line into an argument vector.
//!
//! Field codes are handled as the Desktop Entry spec describes them; `%f`,
//! `%F`, `%u`, `%U` are dropped because ZorinRust opens files itself.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub program: String,
    pub args: Vec<String>,
}

#[derive(Debug, Default, Clone)]
pub struct ExecContext<'a> {
    pub name: Option<&'a str>,
    pub icon: Option<&'a str>,
    pub path: Option<&'a str>,
}

/// Split an `Exec` value into raw arguments, honouring quotes and backslashes.
pub fn tokenize(exec: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut has_token = false;
    let mut quote: Option<char> = None;
    let mut chars = exec.chars();

    while let Some(c) = chars.next() {
        match quote {
            Some(q) => {
                if c == '\\' {
                    match chars.next() {
                        Some(escaped) => current.push(escaped),
                        None => current.push('\\'),
                    }
                } else if c == q {
                    quote = None;
                } else {
                    current.push(c);
                }
            }
            None => match c {
                '"' | '\'' => {
                    quote = Some(c);
                    has_token = true;
                }
                '\\' => match chars.next() {
                    Some(escaped) => {
                        current.push(escaped);
                        has_token = true;
                    }
                    None => current.push('\\'),
                },
                c if c.is_whitespace() => {
                    if has_token {
                        tokens.push(std::mem::take(&mut current));
                        has_token = false;
                    }
                }
                c => {
                    current.push(c);
                    has_token = true;
                }
            },
        }
    }
    if has_token {
        tokens.push(current);
    }
    tokens
}

fn substitute(token: &str, ctx: &ExecContext<'_>) -> Option<Vec<String>> {
    if !token.contains('%') {
        return Some(vec![token.to_string()]);
    }
    let mut out = String::new();
    let mut extra: Vec<String> = Vec::new();
    let mut chars = token.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('%') => out.push('%'),
            Some('c') => out.push_str(ctx.name.unwrap_or("")),
            Some('k') => out.push_str(ctx.path.unwrap_or("")),
            Some('i') => {
                if let Some(icon) = ctx.icon {
                    extra.push("--icon".to_string());
                    extra.push(icon.to_string());
                }
            }
            // %f %F %u %U %d %D %n %N %v %m: nothing to pass on.
            Some(_) => {}
            None => out.push('%'),
        }
    }
    let mut result = Vec::new();
    if !out.is_empty() {
        result.push(out);
    }
    result.extend(extra);
    Some(result)
}

/// Expand a full `Exec` value. `None` when the line has no program at all.
pub fn expand(exec: &str, ctx: &ExecContext<'_>) -> Option<Command> {
    let mut argv: Vec<String> = Vec::new();
    for token in tokenize(exec) {
        argv.extend(substitute(&token, ctx)?);
    }
    let mut iter = argv.into_iter();
    let program = iter.next()?;
    if program.trim().is_empty() {
        return None;
    }
    Some(Command {
        program,
        args: iter.collect(),
    })
}

/// Wrap a command for entries that ask for a terminal window.
pub fn in_terminal(command: Command, terminal: &str) -> Command {
    let mut args = vec!["-e".to_string(), command.program];
    args.extend(command.args);
    Command {
        program: terminal.to_string(),
        args,
    }
}

/// Terminal emulator to use for `Terminal=true` entries.
pub fn default_terminal() -> String {
    for key in ["TERMINAL", "COLORTERM"] {
        if let Ok(value) = std::env::var(key) {
            if !value.trim().is_empty() {
                return value;
            }
        }
    }
    "x-terminal-emulator".to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_command_splits_on_whitespace() {
        let cmd = expand("nautilus --new-window", &ExecContext::default()).unwrap();
        assert_eq!(cmd.program, "nautilus");
        assert_eq!(cmd.args, vec!["--new-window"]);
    }

    #[test]
    fn quoted_arguments_keep_spaces() {
        let cmd = expand(
            "sh -c \"echo 'hello world' && sleep 1\"",
            &ExecContext::default(),
        )
        .unwrap();
        assert_eq!(cmd.program, "sh");
        assert_eq!(cmd.args[0], "-c");
        assert_eq!(cmd.args[1], "echo 'hello world' && sleep 1");
    }

    #[test]
    fn file_and_url_codes_are_dropped() {
        let cmd = expand("gedit %F", &ExecContext::default()).unwrap();
        assert_eq!(cmd.args, Vec::<String>::new());
        let cmd = expand("xdg-open %u", &ExecContext::default()).unwrap();
        assert_eq!(cmd.args, Vec::<String>::new());
    }

    #[test]
    fn name_and_path_codes_expand() {
        let ctx = ExecContext {
            name: Some("Files"),
            icon: None,
            path: Some("/usr/share/applications"),
        };
        let cmd = expand("app --title %c --dir %k", &ctx).unwrap();
        assert_eq!(
            cmd.args,
            vec!["--title", "Files", "--dir", "/usr/share/applications"]
        );
    }

    #[test]
    fn icon_code_expands_to_two_arguments_only_with_an_icon() {
        let ctx = ExecContext {
            name: None,
            icon: Some("utilities-terminal"),
            path: None,
        };
        let cmd = expand("app %i --x", &ctx).unwrap();
        assert_eq!(cmd.args, vec!["--icon", "utilities-terminal", "--x"]);
        let cmd = expand("app %i --x", &ExecContext::default()).unwrap();
        assert_eq!(cmd.args, vec!["--x"]);
    }

    #[test]
    fn double_percent_stays_literal() {
        let cmd = expand("app 100%%", &ExecContext::default()).unwrap();
        assert_eq!(cmd.args, vec!["100%"]);
    }

    #[test]
    fn backslashes_escape_inside_quotes() {
        let cmd = expand("app \"a \\\"b\\\"\"", &ExecContext::default()).unwrap();
        assert_eq!(cmd.args, vec!["a \"b\""]);
    }

    #[test]
    fn empty_exec_yields_none() {
        assert!(expand("", &ExecContext::default()).is_none());
        assert!(expand("   ", &ExecContext::default()).is_none());
        assert!(expand("%U", &ExecContext::default()).is_none());
    }

    #[test]
    fn terminal_wrapper_puts_the_command_after_dash_e() {
        let cmd = Command {
            program: "htop".to_string(),
            args: vec!["-d".to_string(), "5".to_string()],
        };
        let wrapped = in_terminal(cmd, "gnome-terminal");
        assert_eq!(wrapped.program, "gnome-terminal");
        assert_eq!(wrapped.args, vec!["-e", "htop", "-d", "5"]);
    }
}
