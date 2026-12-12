//! # DAF CLI
//!
//! The `daf` command — primary interface for managing agent clusters, running
//! missions, inspecting logs, and provisioning topologies.

use anyhow::Result;
use clap::Parser;
use daf::session::Session;
use std::io::{IsTerminal, Read};
use tracing_subscriber::{EnvFilter, fmt};

use daf::display::banner;
use daf::{Cli, Command};

#[tokio::main]
async fn main() -> Result<()> {
    let Cli {
        config,
        verbose,
        quiet,
        format,
        command,
    } = if std::env::args_os().len() == 1
        && std::io::stdin().is_terminal()
        && std::io::stdout().is_terminal()
    {
        Cli::parse_from(["daf", "tui"])
    } else {
        Cli::parse()
    };

    // ---------- tracing --------------------------------------------------
    let filter = match (quiet, verbose) {
        (true, _) => "error",
        (_, 0) => "info",
        (_, 1) => "debug",
        _ => "trace",
    };

    fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(filter)),
        )
        .with_writer(std::io::stderr)
        .with_ansi(std::io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none())
        .with_target(false)
        .init();

    // ---------- banner ---------------------------------------------------
    if !matches!(
        command,
        Command::Ask { .. } | Command::Web { .. } | Command::Repl(_) | Command::Tui(_)
    ) && !quiet
        && std::io::stderr().is_terminal()
        && !matches!(format, daf::OutputFormat::Json)
    {
        banner();
    }

    // Reconstruct a Cli with a dummy command so exec functions can read
    // global flags (config, verbose, quiet, format). The real command
    // has been moved out for dispatch below.
    let cli = Cli {
        config,
        verbose,
        quiet,
        format,
        command: Command::Status(daf::commands::status::StatusArgs { extended: false }),
    };

    // ---------- dispatch -------------------------------------------------
    match &command {
        Command::Ask {
            settings,
            input,
            topic,
        } => {
            let mut session = Session::new(settings)?;
            if let Some(selector) = topic {
                session.submit(&format!("/kb {selector}")).await?;
            }
            let mut question = String::new();
            if let Some(value) = input {
                question.push_str(value);
            } else {
                anyhow::ensure!(
                    !std::io::stdin().is_terminal(),
                    "pass a question or pipe one on standard input"
                );
                std::io::stdin().take(16385).read_to_string(&mut question)?;
            }
            let reply = session.submit(&question).await?;
            if matches!(cli.format, daf::OutputFormat::Json) {
                println!(
                    "{}",
                    serde_json::json!({"reply":reply, "usage":session.stats()})
                );
            } else if std::io::stdout().is_terminal() {
                println!(
                    "{}",
                    reply.replace(|c: char| c.is_control() && !matches!(c, '\n' | '\t'), "")
                );
            } else {
                println!("{reply}");
            }
            Ok(())
        }
        Command::Repl(args) | Command::Tui(args) => {
            daf::terminal::run(Session::new(args)?, matches!(command, Command::Tui(_))).await
        }
        Command::Web { settings, port } => daf::web::serve(Session::new(settings)?, *port).await,
        Command::Adapter(args) => match daf::commands::adapter::exec(args).await {
            Ok(true) => Ok(()),
            Ok(false) => std::process::exit(1),
            Err(error) => {
                eprintln!("{error:#}");
                std::process::exit(2);
            }
        },
        Command::Knowledge(args) => daf::commands::knowledge::exec(args),
        Command::Review(args) => daf::commands::review::exec(args, &cli).await,
        Command::Init(args) => daf::commands::init::exec(args, &cli).await,
        Command::Run(args) => daf::commands::run::exec(args, &cli).await,
        Command::Agent(cmd) => daf::commands::agent::exec(cmd, &cli).await,
        Command::Provision(args) => daf::commands::provision::exec(args, &cli).await,
        Command::Configure(args) => daf::commands::configure::exec(args, &cli).await,
        Command::Log(cmd) => daf::commands::log::exec(cmd, &cli).await,
        Command::Vault(cmd) => daf::commands::vault::exec(cmd, &cli).await,
        Command::Status(args) => daf::commands::status::exec(args, &cli).await,
    }
}
