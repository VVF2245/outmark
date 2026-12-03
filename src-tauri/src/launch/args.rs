//! The command line: `OutMark.exe --convert <toolId> <file>...` or `--open <toolId> <file>...`.
//!
//! Anything else (no arguments, an unknown flag, no files) is a plain launch. The tool id is not
//! checked here: the parser knows no tools, so an unknown id is told apart later.

use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Convert in the background, with the saved options, and show no window.
    Convert,
    /// Show the tool with the files in its list.
    Open,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LaunchArgs {
    pub mode: Mode,
    pub tool_id: String,
    pub files: Vec<String>,
}

/// Reads the arguments that follow the program path. `None` is a plain launch.
pub fn parse_args(args: &[String]) -> Option<LaunchArgs> {
    let (flag, rest) = args.split_first()?;
    let mode = match flag.as_str() {
        "--convert" => Mode::Convert,
        "--open" => Mode::Open,
        _ => return None,
    };
    let (tool_id, files) = rest.split_first()?;
    let files: Vec<String> = files.iter().filter(|f| !f.is_empty()).cloned().collect();
    if tool_id.is_empty() || files.is_empty() {
        return None;
    }
    Some(LaunchArgs { mode, tool_id: tool_id.clone(), files })
}

/// Makes relative paths absolute against `cwd`: a process started by another one may have been
/// given paths relative to its own working folder, not ours.
pub fn resolve_files(files: Vec<String>, cwd: &str) -> Vec<String> {
    files
        .into_iter()
        .map(|file| {
            if cwd.is_empty() || Path::new(&file).is_absolute() {
                file
            } else {
                Path::new(cwd).join(file).to_string_lossy().into_owned()
            }
        })
        .collect()
}

/// The arguments of this very process.
pub fn from_process() -> Option<LaunchArgs> {
    // `args_os`: `args` panics on a file name that is not valid Unicode
    let args: Vec<String> =
        std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    let cwd = std::env::current_dir().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
    parse_args(&args).map(|a| LaunchArgs { files: resolve_files(a.files, &cwd), ..a })
}

/// The arguments of a later process, as the single-instance plugin forwards them: the whole
/// command line (program path first) and the working folder of that process.
pub fn from_forwarded(argv: &[String], cwd: &str) -> Option<LaunchArgs> {
    let args = parse_args(argv.get(1..)?)?;
    Some(LaunchArgs { files: resolve_files(args.files, cwd), ..args })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn convert_and_open_take_a_tool_and_files() {
        let parsed = parse_args(&strings(&["--convert", "pdf_to_md", "a.pdf", "b.pdf"])).unwrap();
        assert_eq!(parsed.mode, Mode::Convert);
        assert_eq!(parsed.tool_id, "pdf_to_md");
        assert_eq!(parsed.files, strings(&["a.pdf", "b.pdf"]));
        let parsed = parse_args(&strings(&["--open", "md_to_pdf", "notes.md"])).unwrap();
        assert_eq!(parsed.mode, Mode::Open);
    }

    #[test]
    fn anything_else_is_a_plain_launch() {
        assert_eq!(parse_args(&[]), None);
        assert_eq!(parse_args(&strings(&["--unknown", "pdf_to_md", "a.pdf"])), None);
        assert_eq!(parse_args(&strings(&["a.pdf"])), None);
        assert_eq!(parse_args(&strings(&["--convert"])), None);
        assert_eq!(parse_args(&strings(&["--convert", "pdf_to_md"])), None);
        assert_eq!(parse_args(&strings(&["--open", "", "a.pdf"])), None);
        assert_eq!(parse_args(&strings(&["--open", "pdf_to_md", ""])), None);
    }

    #[test]
    fn empty_file_arguments_are_dropped() {
        let parsed = parse_args(&strings(&["--open", "pdf_to_md", "", "a.pdf"])).unwrap();
        assert_eq!(parsed.files, strings(&["a.pdf"]));
    }

    #[test]
    fn relative_paths_follow_the_working_folder() {
        let cwd = std::env::temp_dir();
        let absolute = cwd.join("kept.pdf").to_string_lossy().into_owned();
        let resolved = resolve_files(vec!["a.pdf".into(), absolute.clone()], &cwd.to_string_lossy());
        assert_eq!(resolved[0], cwd.join("a.pdf").to_string_lossy());
        assert_eq!(resolved[1], absolute);
        // without a working folder there is nothing to resolve against
        assert_eq!(resolve_files(vec!["a.pdf".into()], ""), strings(&["a.pdf"]));
    }

    #[test]
    fn forwarded_arguments_skip_the_program_path() {
        let cwd = std::env::temp_dir();
        let argv = strings(&["OutMark.exe", "--open", "pdf_to_md", "a.pdf"]);
        let parsed = from_forwarded(&argv, &cwd.to_string_lossy()).unwrap();
        assert_eq!(parsed.files, vec![cwd.join("a.pdf").to_string_lossy().into_owned()]);
        assert_eq!(from_forwarded(&strings(&["OutMark.exe"]), ""), None);
        assert_eq!(from_forwarded(&[], ""), None);
    }
}
