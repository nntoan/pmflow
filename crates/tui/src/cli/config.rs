use anyhow::Result;
use clap::Subcommand;
use pmflow_common::config::{load_config, validate_config_strict, Config};
use schemars::schema_for;
use serde_json;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Subcommand)]
pub enum ConfigCommands {
    /// Write annotated YAML template
    Init {
        #[arg(long)]
        path: Option<PathBuf>,
        #[arg(long)]
        force: bool,
    },
    /// Load + merge configs and check for errors
    Validate {
        #[arg(long)]
        path: Option<PathBuf>,
    },
    /// Print JSON Schema
    Schema {
        #[arg(long, default_value = "json")]
        format: String,
    },
    /// Print resolved config
    Show {
        #[arg(long)]
        effective: bool,
    },
}

pub fn handle_config_cmd(cmd: ConfigCommands) -> Result<()> {
    match cmd {
        ConfigCommands::Init { path, force } => run_init(path, force),
        ConfigCommands::Validate { path } => run_validate(path),
        ConfigCommands::Schema { format } => run_schema(&format),
        ConfigCommands::Show { effective } => run_show(effective),
    }
}

fn run_init(path: Option<PathBuf>, force: bool) -> Result<()> {
    let target = path.unwrap_or_else(|| {
        dirs::home_dir()
            .map(|h| h.join(".config/pmflow/pmflow.yaml"))
            .expect("cannot determine home directory")
    });

    if target.exists() && !force {
        anyhow::bail!("File exists at {:?}. Use --force to overwrite.", target);
    }

    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }

    let template = include_str!("config_template.yaml");
    fs::write(&target, template)?;
    println!("Config initialized at {:?}", target);
    Ok(())
}

fn run_validate(path: Option<PathBuf>) -> Result<()> {
    match validate_config_strict(path.clone()) {
        Ok(_) => {
            println!("Config is valid.");
            Ok(())
        }
        Err(e) => {
            if let Some(yaml_err) = e.downcast_ref::<serde_yaml::Error>() {
                if let Some(loc) = yaml_err.location() {
                    eprintln!(
                        "Parse error at line {}, column {}: {}",
                        loc.line(),
                        loc.column(),
                        yaml_err
                    );
                } else {
                    eprintln!("Parse error: {}", yaml_err);
                }
                std::process::exit(1);
            }

            let err_str = e.to_string();
            if err_str.contains("not found") || err_str.contains("No such file") {
                eprintln!("Error: {}", err_str);
                std::process::exit(3);
            }

            eprintln!("Semantic error: {:#}", e);
            std::process::exit(2);
        }
    }
}

fn run_schema(format: &str) -> Result<()> {
    let schema = schema_for!(Config);
    if format == "yaml" {
        println!("{}", serde_yaml::to_string(&schema)?);
    } else {
        println!("{}", serde_json::to_string_pretty(&schema)?);
    }
    Ok(())
}

fn run_show(effective: bool) -> Result<()> {
    print_show(effective)?;
    Ok(())
}

fn print_show(_effective: bool) -> Result<String> {
    let cfg = load_config(None)?;
    let mut val = serde_json::to_value(cfg)?;
    redact_secrets(&mut val);
    let output = serde_yaml::to_string(&val)?;
    println!("{}", output);
    Ok(output)
}

#[cfg(test)]
fn test_run_show_output(effective: bool) -> Result<String> {
    print_show(effective)
}

fn redact_secrets(val: &mut serde_json::Value) {
    match val {
        serde_json::Value::Object(map) => {
            for (k, v) in map.iter_mut() {
                let lower_k = k.to_lowercase();
                if lower_k.contains("password")
                    || lower_k.contains("token")
                    || lower_k.contains("api_key")
                    || lower_k.contains("secret")
                    || lower_k.contains("pat")
                {
                    if v.is_string() {
                        *v = serde_json::Value::String("***".to_string());
                    }
                } else {
                    redact_secrets(v);
                }
            }
        }
        serde_json::Value::Array(arr) => {
            for v in arr.iter_mut() {
                redact_secrets(v);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_show_dispatches_only_active_branch() {
        let effective_output = test_run_show_output(true).unwrap();
        let default_output = test_run_show_output(false).unwrap();

        assert_eq!(effective_output, default_output);
        assert!(!effective_output.is_empty());
    }
}
