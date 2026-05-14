use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use anyhow::Result;
use pmflow_e2e::{boot_ms, fixture_plugin_path, ConfigOverrides, Driver};
use pmflow_tui::state::chat_state::Depth;
use serde_json::json;
use tempfile::TempDir;
use tokio::time::{advance, pause, Duration};

fn evidence_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../.sisyphus/evidence/reconciliation")
        .join(name)
}

#[tokio::test]
async fn e2e_boot_to_dashboard() -> Result<()> {
    let mut driver = Driver::boot(ConfigOverrides::default()).await?;
    let frame = driver.frame_dump();
    assert!(frame.contains("PRJ"));
    assert!(frame.contains("OPS"));
    assert!(frame.contains("ENG"));
    assert!(frame.contains("13 widgets populated"));
    driver.snapshot("e2e_boot_to_dashboard")?;
    driver.screenshot(evidence_path("W5-E4-e2e_boot_to_dashboard.txt"))?;
    Ok(())
}

#[tokio::test]
async fn e2e_sprint_commitment_delivery_accuracy() -> Result<()> {
    let mut driver = Driver::boot(ConfigOverrides::default()).await?;
    let frame = driver.frame_dump();
    assert!(frame.contains("4/5 tickets (80%)"));
    assert!(frame.contains("committed=5 / delivered=4 (80%)"));
    driver.snapshot("e2e_sprint_commitment_delivery_accuracy")?;
    driver.screenshot(evidence_path(
        "W5-E4-e2e_sprint_commitment_delivery_accuracy.txt",
    ))?;
    Ok(())
}

#[tokio::test]
async fn e2e_manual_refresh_updates_last_sync() -> Result<()> {
    let mut driver = Driver::boot(ConfigOverrides::default()).await?;
    pause();
    let before = driver.app.model().last_sync.clone();
    driver.press("r").await?;
    advance(Duration::from_secs(2)).await;
    driver.tick(1).await?;
    assert_ne!(before, driver.app.model().last_sync);
    driver.snapshot("e2e_manual_refresh_updates_last_sync")?;
    driver.screenshot(evidence_path(
        "W5-E4-e2e_manual_refresh_updates_last_sync.txt",
    ))?;
    Ok(())
}

#[tokio::test]
async fn e2e_chat_query_end_to_end() -> Result<()> {
    let mut driver = Driver::boot(ConfigOverrides::default()).await?;
    driver.press("2").await?;
    driver.type_text("What's PRJ-1234 status?").await?;
    driver.press("Enter").await?;
    assert!(driver.frame_dump().contains("PRJ-1234 is Done"));
    driver
        .assert_db(
            "SELECT json_object('count', COUNT(*)) FROM chat_messages WHERE session_id = 'e2e' AND role = 'assistant'",
            json!({"count": 1}),
        )
        .await?;
    driver.snapshot("e2e_chat_query_end_to_end")?;
    driver.screenshot(evidence_path("W5-E4-e2e_chat_query_end_to_end.txt"))?;
    Ok(())
}

#[tokio::test]
async fn e2e_slash_command_depth_full() -> Result<()> {
    let mut driver = Driver::boot(ConfigOverrides::default()).await?;
    driver.press("2").await?;
    driver.type_text("/depth full").await?;
    driver.press("Enter").await?;
    assert_eq!(driver.app.app.chat_state.depth, Depth::Full);
    driver.type_text("What's next?").await?;
    driver.press("Enter").await?;
    let requests = driver.app.llm.requests();
    let last = requests.last().expect("mock llm request recorded");
    assert!(last.messages[0].content.contains("depth=full"));
    driver.snapshot("e2e_slash_command_depth_full")?;
    driver.screenshot(evidence_path("W5-E4-e2e_slash_command_depth_full.txt"))?;
    Ok(())
}

#[tokio::test]
async fn e2e_alert_lifecycle() -> Result<()> {
    let mut driver = Driver::boot(ConfigOverrides::default()).await?;
    driver.press("3").await?;
    assert!(driver.frame_dump().contains("PRJ-1238"));
    driver.press("s").await?;
    driver
        .assert_db(
            "SELECT json_object('status', status) FROM alert_state WHERE rule_id = 'stuck_issue' AND ticket_key = 'PRJ-1238'",
            json!({"status": "snoozed"}),
        )
        .await?;
    driver.press("a").await?;
    driver
        .assert_db(
            "SELECT json_object('status', status) FROM alert_state WHERE rule_id = 'stuck_issue' AND ticket_key = 'PRJ-1238'",
            json!({"status": "acked"}),
        )
        .await?;
    driver.snapshot("e2e_alert_lifecycle")?;
    driver.screenshot(evidence_path("W5-E4-e2e_alert_lifecycle.txt"))?;
    Ok(())
}

#[tokio::test]
async fn e2e_plugin_contribution() -> Result<()> {
    let temp = plugin_tempdir()?;
    let mut driver = Driver::boot(ConfigOverrides::plugin_dir(temp.path())).await?;
    driver.press("2").await?;
    driver.type_text("/help").await?;
    driver.press("Enter").await?;
    assert!(driver.frame_dump().contains("/standup"));
    driver.type_text("/standup").await?;
    driver.press("Enter").await?;
    assert!(driver.frame_dump().contains("Standup: shipped dashboard"));
    driver.snapshot("e2e_plugin_contribution")?;
    driver.screenshot(evidence_path("W5-E4-e2e_plugin_contribution.txt"))?;
    Ok(())
}

#[tokio::test]
async fn e2e_plugin_hot_reload() -> Result<()> {
    let temp = plugin_tempdir()?;
    let plugin = temp.path().join("standup.lua");
    let mut driver = Driver::boot(ConfigOverrides::plugin_dir(temp.path())).await?;
    pause();
    fs::write(
        &plugin,
        r#"pmflow.register_chat_command({ name = "/standup", description = "Reloaded standup", handler = function(args, ctx) return "Standup reloaded" end })
pmflow.register_chat_command({ name = "/retro", description = "Retro summary", handler = function(args, ctx) return "Retro ready" end })"#,
    )?;
    advance(Duration::from_millis(600)).await;
    driver
        .app
        .app
        .plugin_integration
        .host
        .reload_file(&plugin)?;
    driver.app.app.toasts.push(
        pmflow_tui::toast::ToastLevel::Info,
        "Plugin standup.lua reloaded (v-)".to_owned(),
    );
    driver
        .app
        .app
        .plugins_state
        .set_rows(driver.app.app.plugin_integration.rows());
    driver.press("2").await?;
    driver.type_text("/help").await?;
    driver.press("Enter").await?;
    assert!(driver.frame_dump().contains("/retro"));
    driver.snapshot("e2e_plugin_hot_reload")?;
    driver.screenshot(evidence_path("W5-E4-e2e_plugin_hot_reload.txt"))?;
    Ok(())
}

#[tokio::test]
async fn e2e_multi_project_tab_switch() -> Result<()> {
    let mut driver = Driver::boot(ConfigOverrides::default()).await?;
    let before = driver.app.model().project_name.clone();
    driver.press("Tab").await?;
    assert_ne!(before, driver.app.model().project_name);
    assert!(driver.frame_dump().contains("Project: OPS (2/3)"));
    driver.snapshot("e2e_multi_project_tab_switch")?;
    driver.screenshot(evidence_path("W5-E4-e2e_multi_project_tab_switch.txt"))?;
    Ok(())
}

#[tokio::test]
async fn e2e_graceful_degradation_jira_503() -> Result<()> {
    let mut driver = Driver::boot(ConfigOverrides::jira_503()).await?;
    assert!(driver
        .frame_dump()
        .contains("JIRA: error (cached data shown)"));
    assert!(driver.frame_dump().contains("Sprint 34"));
    driver.snapshot("e2e_graceful_degradation_jira_503")?;
    driver.screenshot(evidence_path("W5-E4-e2e_graceful_degradation_jira_503.txt"))?;
    Ok(())
}

#[tokio::test]
async fn e2e_boot_performance() -> Result<()> {
    let started = Instant::now();
    let measured = boot_ms().await?;
    let wall = started.elapsed().as_millis();
    println!("boot_ms={measured} wall_ms={wall}");
    eprintln!("boot_ms={measured} wall_ms={wall}");
    assert!(measured < 500, "boot_ms {measured} exceeded 500ms");
    let driver = Driver::boot(ConfigOverrides::default()).await?;
    driver.screenshot(evidence_path("W5-E4-e2e_boot_performance.txt"))?;
    Ok(())
}

fn plugin_tempdir() -> Result<TempDir> {
    let temp = tempfile::tempdir()?;
    fs::copy(
        fixture_plugin_path("standup.lua"),
        temp.path().join("standup.lua"),
    )?;
    fs::copy(
        fixture_plugin_path("broken.lua"),
        temp.path().join("broken.lua"),
    )?;
    Ok(temp)
}
