use assert_cmd::Command;

#[test]
fn fields_subcommand_help_exits_zero() {
    Command::cargo_bin("pmflow")
        .unwrap()
        .args(["fields", "--help"])
        .assert()
        .success();
}

#[test]
fn fields_list_subcommand_help_exits_zero() {
    Command::cargo_bin("pmflow")
        .unwrap()
        .args(["fields", "list", "--help"])
        .assert()
        .success();
}

#[test]
fn fields_refresh_subcommand_help_exits_zero() {
    Command::cargo_bin("pmflow")
        .unwrap()
        .args(["fields", "refresh", "--help"])
        .assert()
        .success();
}

#[test]
fn fields_subcommand_parses_config_flag() {
    Command::cargo_bin("pmflow")
        .unwrap()
        .args([
            "fields",
            "--config",
            "/nonexistent/path.yaml",
            "list",
            "--help",
        ])
        .assert()
        .success();
}

#[test]
fn fields_unknown_subcommand_fails() {
    Command::cargo_bin("pmflow")
        .unwrap()
        .args(["fields", "unknown"])
        .assert()
        .failure();
}
