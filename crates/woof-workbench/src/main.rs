mod markdown;
mod projections;
mod seed;
mod server;
mod store;

use std::env;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use same_file::Handle;
use tracing_subscriber::EnvFilter;

use crate::markdown::render_partition_markdown;
use crate::projections::project_partition;
use crate::server::{build_static_export_html, run_server, ServerConfig};
use crate::store::{WorkbenchError, WorkbenchStore};

const DEFAULT_PORT: u16 = 3847;
const DEFAULT_DATA: &str = ".woof-workbench/partition.jsonl";
const DEFAULT_WEB_DIST: &str = "crates/woof-workbench/web/dist/index.html";
const HELP: &str = "woof-workbench — local document review\n\
  \n\
  OPTIONS:\n\
  \x20 --port <PORT>          Loopback port (default: 3847)\n\
  \x20 --data <PATH>          JSONL log (.woof-workbench/partition.jsonl)\n\
  \x20 --web-dist <PATH>      Built frontend HTML file\n\
  \x20 --dev-origin <ORIGIN>  Allow one additional frontend origin\n\
  \x20 --export-static <PATH> Write an offline HTML export and exit\n\
  \x20 --export-md <PATH>     Write a Markdown brief and exit\n\
  \n\
  Set RUST_LOG=info,woof=debug for kernel debug events.";

struct Options {
  port: u16,
  data: PathBuf,
  web_dist: PathBuf,
  dev_origin: Option<String>,
  export: Option<Export>,
}

enum Export {
  Html(PathBuf),
  Markdown(PathBuf),
}

fn main() -> ExitCode {
  let options = match parse_args(env::args().skip(1)) {
    Ok(Some(options)) => options,
    Ok(None) => {
      println!("{HELP}");
      return ExitCode::SUCCESS;
    }
    Err(err) => {
      eprintln!("error: {err}");
      return ExitCode::FAILURE;
    }
  };
  init_tracing();
  match run(options) {
    Ok(()) => ExitCode::SUCCESS,
    Err(err) => {
      tracing::error!(
        error_kind = err.kind_code(),
        "workbench exited with error"
      );
      eprintln!("error: {err}");
      ExitCode::FAILURE
    }
  }
}

fn init_tracing() {
  let filter = EnvFilter::try_from_default_env()
    .unwrap_or_else(|_| EnvFilter::new("info"));
  let _ = tracing_subscriber::fmt()
    .with_env_filter(filter)
    .compact()
    .try_init();
}

fn parse_args(
  mut args: impl Iterator<Item = String>,
) -> Result<Option<Options>, String> {
  let mut options = Options {
    port: DEFAULT_PORT,
    data: DEFAULT_DATA.into(),
    web_dist: DEFAULT_WEB_DIST.into(),
    dev_origin: None,
    export: None,
  };
  while let Some(flag) = args.next() {
    let mut value = || next_value(&mut args, &flag);
    match flag.as_str() {
      "--port" => {
        let port = value()?;
        options.port = port
          .parse()
          .map_err(|_| format!("Invalid --port value: {port}"))?;
      }
      "--data" => options.data = value()?.into(),
      "--web-dist" => options.web_dist = value()?.into(),
      "--dev-origin" => {
        let origin = value()?;
        if !valid_origin(&origin) {
          return Err(
            "--dev-origin must be an HTTP origin with no path.".into(),
          );
        }
        options.dev_origin = Some(origin);
      }
      "--export-static" | "--export-md" => {
        if options.export.is_some() {
          return Err(
            "Specify only one of --export-static and --export-md.".into(),
          );
        }
        let path = value()?.into();
        options.export = Some(if flag == "--export-static" {
          Export::Html(path)
        } else {
          Export::Markdown(path)
        });
      }
      "--help" | "-h" => return Ok(None),
      _ => return Err(format!("Unknown argument: {flag}")),
    }
  }
  Ok(Some(options))
}

fn next_value(
  args: &mut impl Iterator<Item = String>,
  flag: &str,
) -> Result<String, String> {
  args
    .next()
    .filter(|value| !value.starts_with("--"))
    .ok_or_else(|| format!("Missing value for {flag}"))
}

fn valid_origin(origin: &str) -> bool {
  origin
    .strip_prefix("http://")
    .or_else(|| origin.strip_prefix("https://"))
    .is_some_and(|host| {
      !host.is_empty()
        && !host.contains(['/', '\\', '?', '#', '@'])
        && !host.chars().any(char::is_whitespace)
    })
}

fn run(options: Options) -> Result<(), WorkbenchError> {
  if let Some(export) = options.export {
    let path = match &export {
      Export::Html(path) | Export::Markdown(path) => path,
    };
    if path == &options.data {
      return Err(export_log_collision());
    }
    let original_log = file_handle(&options.data)?;
    let store = WorkbenchStore::open_for_export(options.data.clone())?;
    let content = match export {
      Export::Html(_) => build_static_export_html(&store, &options.web_dist)?,
      Export::Markdown(_) => {
        render_partition_markdown(&project_partition(&store))
      }
    };
    return write_export(path, &options.data, original_log.as_ref(), &content);
  }
  let mut store = WorkbenchStore::open_or_seed(options.data)?;
  run_server(
    &mut store,
    ServerConfig {
      port: options.port,
      web_dist_html: options.web_dist,
      dev_origin: options.dev_origin,
    },
  )
}

fn file_handle(path: &Path) -> io::Result<Option<Handle>> {
  match Handle::from_path(path) {
    Ok(handle) => Ok(Some(handle)),
    Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
    Err(err) => Err(err),
  }
}

fn export_log_collision() -> WorkbenchError {
  WorkbenchError::InvalidRequest(
    "Export destination must not be the --data log.".into(),
  )
}

fn write_export(
  path: &Path,
  data: &Path,
  original_log: Option<&Handle>,
  content: &str,
) -> Result<(), WorkbenchError> {
  if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
    fs::create_dir_all(parent)?;
  }
  // Open without truncating so the file we check is the one we write.
  let create = OpenOptions::new().write(true).create_new(true).open(path);
  let (file, created) = match create {
    Ok(file) => (file, true),
    Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
      (OpenOptions::new().write(true).open(path)?, false)
    }
    Err(err) => return Err(err.into()),
  };
  let mut output = Handle::from_file(file)?;
  // Creating an empty file also makes aliases of a missing log detectable.
  let aliases_log = original_log == Some(&output)
    || file_handle(data)?.as_ref() == Some(&output);
  if aliases_log {
    if created
      && file_handle(path)?.as_ref() == Some(&output)
      && output.as_file().metadata()?.len() == 0
    {
      fs::remove_file(path)?;
    }
    return Err(export_log_collision());
  }
  let file = output.as_file_mut();
  file.set_len(0)?;
  file.write_all(content.as_bytes())?;
  tracing::info!(path = %path.display(), "wrote export");
  Ok(())
}

#[cfg(test)]
mod tests;
