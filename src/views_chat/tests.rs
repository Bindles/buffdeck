use super::{ChatSendPlan, chat_send_plan};

#[test]
fn send_plan_respects_bypass_and_queue_mode() {
    assert_eq!(chat_send_plan(false, false), ChatSendPlan::CliNormal);
    assert_eq!(chat_send_plan(true, false), ChatSendPlan::BuffDeckQueue);
    // Alt+Enter / BYPASS skips both modes and goes straight to the CLI.
    assert_eq!(chat_send_plan(false, true), ChatSendPlan::CliBypass);
    assert_eq!(chat_send_plan(true, true), ChatSendPlan::CliBypass);
}
