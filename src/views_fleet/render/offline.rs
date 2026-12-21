use super::super::*;

impl AppView {
    pub(in crate::views_fleet) fn stop_sharing_btn(cx: &mut Context<Self>) -> Stateful<Div> {
        button_base("fleet-disable", "STOP SHARING", pal().rose, false).on_click(cx.listener(
            |this, _, _, cx| {
                this.set_share_fleet(false, cx);
            },
        ))
    }

    pub(super) fn render_peer_offline(
        &self,
        addr: &str,
        error: Option<&str>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pal();
        let addr_owned = addr.to_string();
        let rm = button_base(format!("peer-remove-{}", addr), "REMOVE", p.rose, false).on_click(
            cx.listener({
                let addr = addr_owned.clone();
                move |this, _, _, cx| {
                    this.remove_peer(&addr, cx);
                }
            }),
        );
        div()
            .flex()
            .items_center()
            .gap_3()
            .w_full()
            .flex_none()
            .p(px(14.))
            .rounded(px(13.))
            .bg(hxa(p.panel, 0.6))
            .border_1()
            .border_color(hxa(p.rose, 0.3))
            .child(
                div()
                    .size(px(34.))
                    .rounded(px(9.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(hxa(p.rose, 0.1))
                    .child(icon(IconName::WifiOff, p.rose, 16.)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_0p5()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .font_weight(FontWeight::BOLD)
                            .text_size(px(13.))
                            .text_color(hx(p.text))
                            .child(addr.to_string()),
                    )
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(10.))
                            .text_color(hx(p.muted))
                            .child(format!(
                                "OFFLINE · {}",
                                error.unwrap_or("no answer from this peer")
                            )),
                    ),
            )
            .child(
                div()
                    .font_family(FONT_MONO)
                    .text_size(px(10.))
                    .text_color(hx(p.faint))
                    .child("retrying every 2s"),
            )
            .child(rm)
            .into_any_element()
    }
}
