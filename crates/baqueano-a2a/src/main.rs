//! `baqueano-a2a` command line: `send` one JSON object to an agent and write the JSON artifact.
//! Exit codes: 0 success, 1 runtime failure, 2 usage or input error (before any request).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use baqueano_a2a::{Budget, Error, MAX_TIMEOUT_SECS, send, write_output};
use clap::error::ErrorKind;
use clap::{Args, CommandFactory, Parser, Subcommand};
use reqwest::Url;
use serde_json::{Map, Value};

#[derive(Debug, Parser)]
#[command(
    name = "baqueano-a2a",
    version,
    about = "Send one JSON object to an A2A agent and write its first JSON artifact to a file.",
    subcommand_required = true,
    arg_required_else_help = true
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Send the JSON object in --input and write the agent's JSON artifact to --output.
    Send(SendArgs),
}

#[derive(Debug, Args)]
struct SendArgs {
    /// Agent base URL (http or https).
    #[arg(long)]
    agent: String,
    /// File holding one JSON object: the message sent to the agent.
    #[arg(long)]
    input: PathBuf,
    /// File to write the returned JSON object to (replaced atomically).
    #[arg(long)]
    output: PathBuf,
    /// Overall deadline in seconds, for the card, the send and all polls.
    #[arg(long, default_value_t = 60, value_parser = parse_timeout)]
    timeout: u64,
}

/// Largest `--input` accepted, in bytes (8 MiB).
const MAX_INPUT_BYTES: u64 = 8 * 1024 * 1024;

fn parse_timeout(raw: &str) -> Result<u64, String> {
    match raw.parse::<u64>() {
        Ok(secs) if (1..=MAX_TIMEOUT_SECS).contains(&secs) => Ok(secs),
        _ => Err(format!(
            "must be a whole number of seconds from 1 to {MAX_TIMEOUT_SECS}"
        )),
    }
}

/// Usage error with exit code 2. The message never echoes the value (it may hold credentials).
fn usage(message: &str) -> ! {
    Cli::command()
        .error(ErrorKind::ValueValidation, message)
        .exit()
}

fn agent_url(raw: &str) -> Url {
    match Url::parse(raw) {
        Ok(url) if matches!(url.scheme(), "http" | "https") && url.host().is_some() => url,
        _ => usage("invalid value for '--agent <AGENT>': must be an http or https URL with a host"),
    }
}

fn read_input(path: &Path) -> Map<String, Value> {
    let mut bytes = Vec::new();
    let read = std::fs::File::open(path)
        .and_then(|file| file.take(MAX_INPUT_BYTES + 1).read_to_end(&mut bytes));
    if let Err(e) = read {
        usage(&format!(
            "--input {}: cannot read file: {e}",
            path.display()
        ));
    }
    if bytes.len() as u64 > MAX_INPUT_BYTES {
        usage(&format!("--input {}: larger than 8 MiB", path.display()));
    }
    match serde_json::from_slice::<Value>(&bytes) {
        Ok(Value::Object(object)) => object,
        Ok(_) => usage(&format!(
            "--input {}: must contain a single JSON object",
            path.display()
        )),
        Err(_) => usage(&format!("--input {}: not valid JSON", path.display())),
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let started = Instant::now();
    let Command::Send(args) = Cli::parse().command;
    let agent = agent_url(&args.agent);
    let input = read_input(&args.input);
    let Some(deadline) = started.checked_add(Duration::from_secs(args.timeout)) else {
        usage("invalid value for '--timeout <SECS>': out of range")
    };
    let budget = Budget {
        deadline,
        secs: args.timeout,
    };
    let outcome = match send(&agent, input, budget).await {
        // The deadline bounds the whole run: nothing is written once it has passed.
        Ok(_) if budget.left().is_none() => Err(Error::Timeout(args.timeout)),
        Ok(object) => write_output(&args.output, &object),
        Err(e) => Err(e),
    };
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("baqueano-a2a: {e}");
            ExitCode::FAILURE
        }
    }
}
