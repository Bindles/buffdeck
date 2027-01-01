# finish-E3: collaboration event correlation

Owner: Lead Buffy (reviewer card done on the lead PC this wave). Wave E. Base: ab2ea84. Status: implemented, no UI edits.

## Scope (allowed files)

- `src/finish/collaboration.rs` (new, pure)
- `src/finish/mod.rs` (module list)
- `docs/tickets/finish-E3.md` (this ticket)

No UI files, no network, no Cargo changes. Bodies use the same `events::redact_summary` as the journal.

## Deliverable (BUFFDECK-FINISH section 6 collaboration)

- Message record: id, task id, ticket id, from/to PC, event time, action (request, acknowledge, transfer, question, result, reject), parent id, delivery (sending, delivered, queued, failed), purpose, attachment, redacted summary, tool-update flag.
- `normalize`: folds duplicate deliveries by message id (a delivered copy wins over queued/sending), counts duplicates, sorts by event time then id, redacts and caps bodies at 240 chars.
- `correlate`: builds threads per task with event-time order; edges only when a message names a parent that exists (request -> acknowledge -> result, etc.); a missing or absent parent on a non-request action gives an unresolved marker and no edge (no proximity links); repeated tool updates collapse into a per-thread count; map columns requested / in progress / review / returned from the latest non-tool action.
- `select` and `pair_for`: one synchronized selection for both views (message row and edge ids); selecting a message reveals its edges without dropping state.
- `new_since`: reading position counts rows read and rows that arrived after it; jumping to live leaves zero new.
- `text_path`: chronological plain-text fallback for keyboard users with delivery state and unresolved markers.

## Acceptance cases (tests in `src/finish/collaboration.rs`)

1. `request_ack_result_form_one_thread_and_edges`.
2. `duplicate_delivery_is_folded_and_delivered_copy_wins`.
3. `missing_parent_gets_unresolved_marker_and_no_edge`.
4. `non_request_without_parent_is_unresolved_and_no_speculative_link`.
5. `out_of_order_arrival_sorts_by_event_time`.
6. `offline_message_shows_queued_and_failed_shows_failed`.
7. `repeated_tool_updates_collapse_into_a_count`.
8. `map_columns_follow_latest_action`.
9. `one_selection_reaches_both_views_and_live_reading_position_holds`.
10. `bodies_are_redacted_and_capped_before_display`.

## Evidence

`cargo test --bin buffdeck finish::` (log `C:\Users\B1NDL\flock\tmp\finish-e-test.log`).

## Known gaps

- The view layer (F3) that draws the thread and map from `Correlated` is not built; the data contract and keyboard text path are ready for it.
- No persistence: messages are passed in by the caller.

## Astra integration after a225f33

Self-references, parents from other tasks and mismatched explicit ticket IDs stay unresolved. Regression test covers self and cross-task parents. UI and transport remain pending.
