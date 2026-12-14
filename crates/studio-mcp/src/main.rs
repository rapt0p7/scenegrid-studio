//! Executable stdio JSON-RPC 2.0 MCP server binary (`studio-mcp`).

use std::ffi::OsString;
use std::io;
use std::path::PathBuf;
use std::process::ExitCode;

use studio_mcp::{McpStdioServer, SERVER_NAME, SERVER_VERSION};

#[derive(Debug, PartialEq, Eq)]
enum CliAction {
    Run { workspace: Option<PathBuf> },
    Help,
    Version,
}

fn parse_cli_args<I, S>(args: I) -> Result<CliAction, String>
where
    I: IntoIterator<Item = S>,
    S: Into<OsString>,
{
    let mut workspace: Option<PathBuf> = None;
    let mut iter = args.into_iter().skip(1).map(Into::into);

    while let Some(arg) = iter.next() {
        let arg_str = arg.to_string_lossy();
        match arg_str.as_ref() {
            "-h" | "--help" => return Ok(CliAction::Help),
            "-V" | "--version" => return Ok(CliAction::Version),
            "--workspace" => {
                let Some(dir) = iter.next() else {
                    return Err("--workspace requires a directory path".to_string());
                };
                if dir.is_empty() {
                    return Err("--workspace directory path must not be empty".to_string());
                }
                workspace = Some(PathBuf::from(dir));
            }
            _ => {
                if let Some(dir) = arg_str.strip_prefix("--workspace=") {
                    if dir.is_empty() {
                        return Err("--workspace directory path must not be empty".to_string());
                    }
                    workspace = Some(PathBuf::from(dir));
                } else {
                    return Err(format!(
                        "unknown argument '{arg_str}' (use --help for usage)"
                    ));
                }
            }
        }
    }

    Ok(CliAction::Run { workspace })
}

fn print_help() {
    println!(
        "\
{SERVER_NAME} {SERVER_VERSION}
SceneGrid Studio stdio JSON-RPC 2.0 MCP server

USAGE:
    studio-mcp [OPTIONS]

OPTIONS:
    --workspace <DIR>    Workspace root directory for project/WAV/export paths
                         (defaults to current working directory)
    -h, --help           Print help information
    -V, --version        Print version information"
    );
}

fn run() -> Result<(), String> {
    match parse_cli_args(std::env::args_os())? {
        CliAction::Help => {
            print_help();
            Ok(())
        }
        CliAction::Version => {
            println!("{SERVER_NAME} {SERVER_VERSION}");
            Ok(())
        }
        CliAction::Run { workspace } => {
            let workspace_dir = match workspace {
                Some(dir) => dir,
                None => std::env::current_dir()
                    .map_err(|err| format!("failed to resolve current directory: {err}"))?,
            };
            let mut server = McpStdioServer::new(&workspace_dir)
                .map_err(|err| format!("failed to initialize workspace boundary: {err}"))?;
            let stdin = io::stdin();
            let stdout = io::stdout();
            server
                .run_stdio(stdin.lock(), stdout.lock())
                .map_err(|err| format!("stdio transport error: {err}"))?;
            Ok(())
        }
    }
}

fn main() -> ExitCode {
    if let Err(err) = run() {
        eprintln!("error: {err}");
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use std::assert_matches;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    use studio_mcp::McpToolError;

    use super::*;

    #[test]
    fn cli_parses_default_workspace_help_and_version() {
        assert_eq!(
            parse_cli_args(["studio-mcp"]),
            Ok(CliAction::Run { workspace: None })
        );
        assert_eq!(
            parse_cli_args(["studio-mcp", "--workspace", "projects/demo"]),
            Ok(CliAction::Run {
                workspace: Some(PathBuf::from("projects/demo"))
            })
        );
        assert_eq!(
            parse_cli_args(["studio-mcp", "--workspace=projects/demo"]),
            Ok(CliAction::Run {
                workspace: Some(PathBuf::from("projects/demo"))
            })
        );
        assert_eq!(
            parse_cli_args(["studio-mcp", "--help"]),
            Ok(CliAction::Help)
        );
        assert_eq!(parse_cli_args(["studio-mcp", "-h"]), Ok(CliAction::Help));
        assert_eq!(
            parse_cli_args(["studio-mcp", "--version"]),
            Ok(CliAction::Version)
        );
        assert_eq!(parse_cli_args(["studio-mcp", "-V"]), Ok(CliAction::Version));
    }

    #[test]
    fn cli_rejects_unknown_flags_and_missing_workspace_value() {
        assert!(parse_cli_args(["studio-mcp", "--unknown"]).is_err());
        assert!(parse_cli_args(["studio-mcp", "positional"]).is_err());
        assert!(parse_cli_args(["studio-mcp", "--workspace"]).is_err());
        assert!(parse_cli_args(["studio-mcp", "--workspace", ""]).is_err());
        assert!(parse_cli_args(["studio-mcp", "--workspace="]).is_err());
    }

    #[test]
    fn server_rejects_nonexistent_or_non_directory_workspace() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let base = std::env::temp_dir().join(format!(
            "scenegrid-mcp-cli-test-{}-{nanos}",
            std::process::id()
        ));
        fs::create_dir_all(&base).unwrap();

        let missing = base.join("does-not-exist");
        assert_matches!(
            McpStdioServer::new(&missing),
            Err(McpToolError::InvalidPath { .. })
        );

        let file_path = base.join("not-a-dir.txt");
        fs::write(&file_path, "hello").unwrap();
        assert_matches!(
            McpStdioServer::new(&file_path),
            Err(McpToolError::InvalidPath { .. })
        );

        let _ = fs::remove_dir_all(&base);
    }
}
