use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use clap::{Args, Parser, Subcommand, ValueEnum};

use upgradecheck::diff::Decoding;
use upgradecheck::fetch::{fetch_wasm, looks_like_contract_id};
use upgradecheck::report::{Format, Verdict};
use upgradecheck::source::{merge_into, read_source};
use upgradecheck::spec::{ContractSpec, read_spec};
use upgradecheck::storage::Config;
use upgradecheck::{Options, check, check_interface, migrate};

/// Exit code for usage, input and network errors.
const ERROR_EXIT: u8 = 3;

#[derive(Parser)]
#[command(
    name = "upgradecheck",
    version,
    about = "Storage-compatibility checker for Soroban contract upgrades"
)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Args)]
struct Inputs {
    /// Old version: a local .wasm file or a deployed contract ID (C...)
    #[arg(long)]
    old: String,
    /// New version: a local .wasm file or a deployed contract ID (C...)
    #[arg(long)]
    new: String,
    /// Stellar RPC URL, needed when --old or --new is a contract ID
    #[arg(long, env = "UPGRADECHECK_RPC_URL", hide_env_values = true)]
    rpc_url: Option<String>,
    /// Rust source (file or directory) the old Wasm was built from
    #[arg(long)]
    old_source: Option<PathBuf>,
    /// Rust source (file or directory) the new Wasm was built from
    #[arg(long)]
    new_source: Option<PathBuf>,
}

#[derive(Clone, Copy, ValueEnum)]
enum DecodingArg {
    Strict,
    Tolerant,
}

#[derive(Args)]
struct CheckArgs {
    #[command(flatten)]
    inputs: Inputs,
    /// Path to upgradecheck.toml (defaults to ./upgradecheck.toml when it exists)
    #[arg(long)]
    config: Option<PathBuf>,
    /// Also count interface and error-code changes towards the verdict
    #[arg(long)]
    include_interface: bool,
    /// Override how the new contract unpacks structs
    #[arg(long, value_enum)]
    struct_decoding: Option<DecodingArg>,
}

#[derive(Args)]
struct Output {
    /// Output format: text, json or markdown
    #[arg(long, default_value = "text", value_parser = parse_format)]
    format: Format,
}

#[derive(Subcommand)]
enum Cmd {
    /// Compare the stored types of two versions
    Check {
        #[command(flatten)]
        args: CheckArgs,
        #[command(flatten)]
        output: Output,
    },
    /// Compare public functions, their types and error enums only
    DiffInterface {
        #[command(flatten)]
        inputs: Inputs,
        #[command(flatten)]
        output: Output,
    },
    /// Write a migration skeleton for the changed stored types
    Migrate {
        #[command(flatten)]
        args: CheckArgs,
        /// File to create; printed to stdout when omitted
        #[arg(long)]
        out: Option<PathBuf>,
        /// Replace --out if it already exists
        #[arg(long, requires = "out")]
        force: bool,
    },
    /// Like `check`, but only fails for the verdicts listed in --fail-on
    Ci {
        #[command(flatten)]
        args: CheckArgs,
        #[command(flatten)]
        output: Output,
        /// Comma separated verdicts that fail the run
        #[arg(
            long,
            default_value = "breaking,migration-required,inconclusive",
            value_delimiter = ',',
            value_parser = parse_verdict
        )]
        fail_on: Vec<Verdict>,
    },
}

fn parse_format(s: &str) -> Result<Format, String> {
    Format::parse(s).ok_or_else(|| "expected text, json or markdown".into())
}

fn parse_verdict(s: &str) -> Result<Verdict, String> {
    Verdict::parse(s)
        .ok_or_else(|| "expected compatible, inconclusive, migration-required or breaking".into())
}

fn load_spec(
    what: &str,
    input: &str,
    source: Option<&Path>,
    rpc_url: Option<&str>,
) -> Result<ContractSpec> {
    let bytes = if Path::new(input).is_file() {
        std::fs::read(input).with_context(|| format!("cannot read {input}"))?
    } else if looks_like_contract_id(input) {
        let Some(url) = rpc_url else {
            bail!("--{what} is a contract ID; pass --rpc-url or set UPGRADECHECK_RPC_URL");
        };
        fetch_wasm(url, input)?
    } else {
        bail!("--{what} `{input}` is neither an existing file nor a contract ID (C...)");
    };
    let mut spec = read_spec(&bytes).with_context(|| format!("reading the spec of --{what}"))?;
    if let Some(path) = source {
        merge_into(&mut spec, read_source(path)?)
            .with_context(|| format!("reading --{what}-source"))?;
    }
    Ok(spec)
}

fn load_both(i: &Inputs) -> Result<(ContractSpec, ContractSpec)> {
    let url = i.rpc_url.as_deref();
    Ok((
        load_spec("old", &i.old, i.old_source.as_deref(), url)?,
        load_spec("new", &i.new, i.new_source.as_deref(), url)?,
    ))
}

fn load_config(path: Option<&Path>) -> Result<Config> {
    let default = Path::new("upgradecheck.toml");
    match path {
        Some(p) => Config::load(p),
        None if default.is_file() => Config::load(default),
        None => Ok(Config::default()),
    }
}

struct Loaded {
    old: ContractSpec,
    new: ContractSpec,
    config: Config,
    options: Options,
}

fn load(args: &CheckArgs) -> Result<Loaded> {
    let config = load_config(args.config.as_deref())?;
    let (old, new) = load_both(&args.inputs)?;
    let options = Options {
        include_interface: args.include_interface,
        decoding: args.struct_decoding.map(|d| match d {
            DecodingArg::Strict => Decoding::Strict,
            DecodingArg::Tolerant => Decoding::Tolerant,
        }),
    };
    Ok(Loaded {
        old,
        new,
        config,
        options,
    })
}

fn run(command: Cmd) -> Result<u8> {
    match command {
        Cmd::Check { args, output } => {
            let l = load(&args)?;
            let report = check(&l.old, &l.new, &l.config, l.options);
            print!("{}", report.render(output.format));
            Ok(report.verdict.exit_code())
        }
        Cmd::DiffInterface { inputs, output } => {
            let (old, new) = load_both(&inputs)?;
            let report = check_interface(&old, &new);
            print!("{}", report.render(output.format));
            Ok(report.verdict.exit_code())
        }
        Cmd::Migrate { args, out, force } => {
            let l = load(&args)?;
            let report = check(&l.old, &l.new, &l.config, l.options);
            for reason in &report.unverified {
                eprintln!("unverified: {reason}");
            }
            let Some(code) = migrate::generate(&l.old, &l.new, &l.config, &report) else {
                eprintln!(
                    "no changed stored type to migrate (verdict: {})",
                    report.verdict.as_str()
                );
                return Ok(report.verdict.exit_code());
            };
            match out {
                None => print!("{code}"),
                Some(path) => {
                    if path.exists() && !force {
                        bail!("{} exists; pass --force to replace it", path.display());
                    }
                    std::fs::write(&path, code)
                        .with_context(|| format!("cannot write {}", path.display()))?;
                    eprintln!("wrote {}", path.display());
                }
            }
            Ok(0)
        }
        Cmd::Ci {
            args,
            output,
            fail_on,
        } => {
            let l = load(&args)?;
            let report = check(&l.old, &l.new, &l.config, l.options);
            print!("{}", report.render(output.format));
            Ok(if fail_on.contains(&report.verdict) {
                report.verdict.exit_code()
            } else {
                0
            })
        }
    }
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(e) => {
            // Clap exits with 2 by default, which would read as `breaking`.
            let _ = e.print();
            return ExitCode::from(if e.use_stderr() { ERROR_EXIT } else { 0 });
        }
    };
    match run(cli.command) {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(ERROR_EXIT)
        }
    }
}
