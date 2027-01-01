//! Local practice only. No provider, project, or shared inbox receives demo actions.
use super::*;
const TOUR: [(&str, &str, &str); 6] = [
    (
        "Welcome to BuffDeck",
        "Start on this PC. Try a sample project here, or skip the tour to open a folder or start an idea below. The demo only saves your place.",
        "Try the demo",
    ),
    (
        "Find your tools",
        "Team lists available providers and usage. An installed tool might still need sign-in. Check its allowance before starting. Freebuff sessions start with you.",
        "Check access",
    ),
    (
        "Choose where to work",
        "Stay on this PC for the sample. Pair only computers you trust. Check the destination and permissions before sharing files. A paid plan is never required.",
        "Use this PC",
    ),
    (
        "Choose a goal",
        "Sample project · Garden notes. Add a search field so a gardener can find notes by plant name. Keep every existing note intact.",
        "Plan search",
    ),
    (
        "Answer a question",
        "Sample decision · Should search also scan private notes? Limit this task to plant names. You can review live questions in Needs you.",
        "Plant names only",
    ),
    (
        "Review the result",
        "Sample proof · Before, every query returned 12 notes. After, mint returns 2 matching notes. Clearing the search restores all 12. Private notes were excluded. No real files changed.",
        "Finish demo",
    ),
];

impl AppView {
    pub(super) fn welcome_panel(&self, cx: &mut Context<Self>) -> Div {
        let p = pal();
        let step = usize::from(self.settings.welcome_step).min(TOUR.len() - 1);
        let (title, description, next) = TOUR[step];
        let mut controls = div().flex().flex_wrap().gap(px(SM)).child(
            one_btn("tour-next", next, p.accent, true).on_click(cx.listener(
                move |this, _, _, cx| {
                    if step + 1 == TOUR.len() {
                        this.settings.seen_welcome = true;
                        this.settings.welcome_step = 0;
                    } else {
                        this.settings.welcome_step = (step + 1) as u8;
                    }
                    this.save_settings();
                    cx.notify();
                },
            )),
        );
        if step > 0 {
            controls = controls.child(one_btn("tour-back", "Back", p.secondary, false).on_click(
                cx.listener(move |this, _, _, cx| {
                    this.settings.welcome_step = (step - 1) as u8;
                    this.save_settings();
                    cx.notify();
                }),
            ));
        }
        controls = controls.child(
            one_btn("tour-skip", "Skip tour", p.secondary, false).on_click(cx.listener(
                |this, _, _, cx| {
                    this.settings.seen_welcome = true;
                    this.save_settings();
                    this.toast("Resume the tour in Settings → Advanced.", pal().accent);
                    cx.notify();
                },
            )),
        );
        let body = div()
            .flex()
            .flex_col()
            .gap(px(SM))
            .p(px(MD))
            .child(help_line(description))
            .child(controls);
        section_card(
            title,
            &format!("{} / {}", step + 1, TOUR.len()),
            p.accent,
            body.into_any_element(),
        )
    }
}
