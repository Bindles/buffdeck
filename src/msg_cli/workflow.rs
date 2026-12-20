//! `buffdeck-msg workflow status|set`: main workflow preset in settings.json.

use serde_json::Value;
use serde_json::json;

fn workflow_order_text(
    preset: crate::providers::WorkflowPreset,
    role: crate::providers::SlotRole,
) -> String {
    crate::providers::role_order(preset, role)
        .iter()
        .map(|p| p.alias())
        .collect::<Vec<_>>()
        .join(", ")
}

fn workflow_status_json(preset: crate::providers::WorkflowPreset) -> Value {
    use crate::providers::{self, SlotRole};
    json!({
        "ok": true,
        "preset": preset.as_str(),
        "label": preset.label(),
        "description": preset.description(),
        "summary": providers::preset_summary(preset),
        "capabilities": providers::capabilities_line(),
        "heavy_order": workflow_order_text(preset, SlotRole::Heavy),
        "support_order": workflow_order_text(preset, SlotRole::Support),
        "caps": {
            "freebuff_cli": providers::MAX_FREEBUFF_CLI,
            "freebuff_desktop": providers::MAX_FREEBUFF_DESKTOP,
        },
    })
}

/// `buffdeck-msg workflow status|set <preset>`: read or edit the main
/// workflow preset in settings.json. Works with BuffDeck closed.
pub(super) fn workflow_cli(args: &[String]) -> i32 {
    use crate::providers::{self, SlotRole, WorkflowPreset};
    let sub = args
        .first()
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();
    let sub = if sub.is_empty() {
        "status".to_string()
    } else {
        sub
    };
    let json_out = args.iter().any(|a| a == "--json");
    match sub.as_str() {
        "status" | "show" => {
            let preset = crate::config::load_settings().workflow_preset;
            if json_out {
                println!("{}", workflow_status_json(preset));
            } else {
                println!("Workflow preset: {} ({})", preset.label(), preset.as_str());
                println!("  {}", preset.description());
                println!("  {}", providers::preset_summary(preset));
                println!("  {}", providers::capabilities_line());
                println!(
                    "  Heavy order: {}",
                    workflow_order_text(preset, SlotRole::Heavy)
                );
                println!(
                    "  Support order: {}",
                    workflow_order_text(preset, SlotRole::Support)
                );
                println!(
                    "  Freebuff caps: {} CLI + {} Desktop max, human-started only; 2 Desktop never allowed.",
                    providers::MAX_FREEBUFF_CLI,
                    providers::MAX_FREEBUFF_DESKTOP
                );
            }
            0
        }
        "set" => {
            let Some(raw) = args.get(1) else {
                eprintln!(
                    "buffdeck-msg: usage: buffdeck-msg workflow set <freebuff_center|desktop_models|desktop_cli_same_account>"
                );
                return 1;
            };
            let Some(preset) = WorkflowPreset::parse(raw) else {
                eprintln!(
                    "buffdeck-msg: unknown workflow preset '{}' (use freebuff_center, desktop_models, or desktop_cli_same_account)",
                    raw
                );
                return 1;
            };
            let mut settings = crate::config::load_settings();
            if settings.workflow_preset == preset {
                println!(
                    "Workflow preset is already {} ({}).",
                    preset.label(),
                    preset.as_str()
                );
                return 0;
            }
            settings.workflow_preset = preset;
            if let Err(e) = crate::config::save_settings(&settings) {
                eprintln!("buffdeck-msg: could not save settings: {}", e);
                return 1;
            }
            println!(
                "Workflow preset set to {} ({}).",
                preset.label(),
                preset.as_str()
            );
            println!("{}", providers::preset_summary(preset));
            println!(
                "If BuffDeck is running, pick the same preset in CONFIG → PROVIDERS → WORKFLOW so it applies now."
            );
            0
        }
        other => {
            eprintln!(
                "buffdeck-msg: unknown workflow command '{}' (use status or set <preset>)",
                other
            );
            1
        }
    }
}

#[cfg(test)]
mod workflow_cli_tests {
    use super::*;
    use crate::msg_cli::help::WORKFLOW_HELP;

    #[test]
    fn workflow_help_lists_status_set_and_presets() {
        let help = WORKFLOW_HELP.join("\n");
        assert!(help.contains("buffdeck-msg workflow status"));
        assert!(help.contains("buffdeck-msg workflow set <preset>"));
        assert!(help.contains("freebuff_center"));
        assert!(help.contains("desktop_models"));
        assert!(help.contains("desktop_cli_same_account"));
        assert!(help.contains("works with BuffDeck closed"));
    }

    #[test]
    fn workflow_status_json_reports_orders_and_caps() {
        let v = workflow_status_json(crate::providers::WorkflowPreset::DesktopModels);
        assert_eq!(v["ok"], true);
        assert_eq!(v["preset"], "desktop_models");
        assert_eq!(v["caps"]["freebuff_desktop"].as_u64(), Some(1));
        assert_eq!(v["caps"]["freebuff_cli"].as_u64(), Some(1));
        let heavy = v["heavy_order"].as_str().unwrap_or("");
        let support = v["support_order"].as_str().unwrap_or("");
        assert!(heavy.starts_with("kilo"), "{heavy}");
        assert!(support.starts_with("kilo"), "{support}");
        assert!(!v["summary"].as_str().unwrap_or("").is_empty());
        let center = workflow_status_json(crate::providers::WorkflowPreset::FreebuffCenter);
        assert_eq!(center["preset"], "freebuff_center");
        assert!(
            center["heavy_order"]
                .as_str()
                .unwrap_or("")
                .starts_with("freebuff")
        );
    }
}
