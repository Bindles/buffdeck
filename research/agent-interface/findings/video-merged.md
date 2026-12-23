# Video merged: what three full watches agree on and where they differ

Talk: **"RuneScape Bench: MMOs for Agents"**, Max Bittker, Recurse Center "Localhost" series, October 2026, 46:54. https://www.youtube.com/watch?v=cNm4zyUtWj0

Three separate agents each watched the full talk without seeing the others. Each read all 1,403 transcript lines (0:00 to 46:53) and viewed 20 to 38 frames from the 46:54 recording:
- `video-1.md`: 38 frames viewed, plus OCR-free slide reading.
- `video-2.md`: 188 frames extracted, OCR on all, 20 frames viewed with eyes.
- `video-3.md`: 141 frames extracted, 20 viewed, plus public repo and web checks.

Transcript source for all three: the auto captions, fetched with `youtube-transcript-api` because the YouTube subtitle file download hit HTTP 429. Frames came from the downloaded 640x360 MP4 (format 18) and `imageio-ffmpeg`.

## Agreed facts

1. **Who and what.** Max Bittker, game designer (Websim, Sandspiel, Orb.farm), Recurse Center alum. Two projects:
   - **RS-SDK**: a TypeScript library that lets code run and drive one character on a RuneScape server. It runs on the open fan server Lost City / 2004Scape, not the paid game. https://github.com/MaxBittker/rs-sdk
   - **RuneBench**: a benchmark for how well a model writes RS-SDK code to reach goals in a limited time. https://github.com/MaxBittker/RuneBench, https://maxbittker.github.io/runebench/

2. **The failed browser attempt.** At about 11:10 he plugged Claude Code into a browser and let it play the RuneScape tutorial from pixels only: look at a screenshot, click screen coordinates. Model: "Opus 5.5 ... cutting edge" [11:30]. Result: "it really sucks at this task" [11:36].
   - It has to think before each step; the world and the tutorial guide keep moving [11:38-11:41].
   - Clicks are not precise; it clicks outside the house [11:42-11:48].
   - The Claude Code note on screen: the client has deliberate camera drift; "screenshot-to-click latency keeps making me miss" (frames ~11:37 and ~11:52).
   - The browser view was only **756x403** pixels.
   - Same lesson from his childhood bots: AutoHotkey click playback drifted until "your character would be running into a wall for 5 hours" [06:36-06:43]; color bots were lured by wearing the same color [07:09-07:25].

3. **The interface he built.**
   - **Move:** "take this graphical client that's meant to speak images and key presses and restructure it so that it can also be viewed as structured data and it has a bunch of TypeScript functions to send these packets" [12:50-13:12]. "Now it's shaped like code and this thing is insanely good at code" [13:17].
   - **Version 1 (raw):** game state as one JSON object (`sdk.getState()`: player, skills, inventory, nearby) and one TypeScript function per game opcode (`sdk.sendMove`, `sdk.sendInteractLoc`, `sdk.sendUseItemOnItem`, ...). It gave "a lot more success" [14:08] but agents were slow and still hit walls at packet level [14:26-14:35].
   - **Version 2 (high level):** async functions that do one whole action ("like trying to cut down a tree"), return clear results and error codes, and can be awaited [19:13-19:28]. Example: `await bot.chopTree({trees})` returns `{success, message, logs}`.
   - **Two tiers, plumbing + porcelain**, borrowed from Git. Keep both: when the high level is missing or buggy, drop to the raw level. "Agents love this kind of two-tiered approach, where if they need something, it's always there" [20:07].
   - **Game knowledge as docs:** shops, quests, wiki knowledge became markdown files in folders. "You don't have to do anything more complicated than that" [15:47-16:00].
   - **Feedback loop built into the tool:** `sdk.bugReport()` so any agent can report a rough edge and keep going [20:15-20:28]. He runs "agent farming" (several agents overnight), reads their complaints in the morning, throws out the lazy ones ("make a function that does my whole task"), and fixes real observed problems [16:32-18:30]. Engineers must sometimes tell agents "no" (Anthropic quote on slide, ~18:45).
   - **Agents write long-running code**, not one tiny call per thought: a loop runs 20 minutes, the model wakes only to tweak or fix it [20:45-21:13]. One swarm was one JavaScript file with one model waking daily [21:41-21:56].

4. **Tool-design rules he states.** Slide "Building for agents" (~15:00-16:05):
   - Start with the most raw, powerful version of the tool; do not over-simplify; "sometimes step one is the only step" [15:04].
   - Express ideas in old formats agents know: files, network requests, Linux-style text, markdown folders [15:23-15:47].
   - Do not guess what agents find hard: run them, observe real failures, patch one thing at a time [16:02-16:29].
   - Keep the difficulty in the task, not in the format [14:44-14:49]; do not build a "do my whole task" button [17:47].
   - Use the agent as a test subject; improve the tool from real runs.

5. **The "10000x+" claim is not in this video.** All three independently grepped the full transcript, the description/chapters, the frame OCR/text, and the public repo and web pages: no "10000x", "10,000x", or "10k" efficiency claim exists in this recording. It may come from another talk (New Collectives, 2026-09-15, "Agent swarm economies inside RuneScape" speaks of a "10x improvement" in nine months, not 10,000x) or a post we did not find. Treat "10000x+" as **unverified and not attributable to this talk**.

   The real numbers the talk gives:
   - High-level layer: agents write the game in **"20% the lines of code"** of raw packets [19:31], i.e. about 5x fewer lines.
   - Cost: some models cost ~$30/hour while others get a good score "for like 100 times cheaper" [29:59-30:05]; some runs are about 40x cheaper.
   - RuneBench, 10 months after Opus 4.5 (slide ~30:45-31:07): Opus 5.5 **13x higher score, same price**; GPT-6 Astra **17x higher score, 4.6x the price**; DS V4.1 Flash **5.0x higher score, 40x cheaper**.
   - Scores are log-averaged over 16 skills, so a 0.3 jump is a large multiplier [28:43].
   - Agent runs are much longer and cheaper because code does the long loop: "more bang for your buck in terms of the efficiency of how much AI you're using versus how much just traditional code" [21:09-21:17].
   - Benchmark design: score the **peak 15-second productivity window** over a 30-minute run, not total XP, so exploring is rewarded [26:35-27:20]. Each RuneBench run uses the server at 8x speed (README).

## Disagreements and small differences

- **Model names and exact transcript wording.** Auto captions spell some model names differently between watches ("Deep Seek V4.1 Flash", "Deep Sea QV 4.1 Flash", "Gemini 4 Argon", "GPT-6.1 Sol"). The slides show GPT-6 Astra, Gemini 4 Argon, GPT-6.1 Sol, DS V4.1 Flash, GLM 5.3 Flash, Opus 4.5/5.5. Use slide text, not captions, for names and numbers.
- **Frame counts and method differ** (38 manual frames, 20 frames plus OCR of 188, 20 frames plus web). No conflict in what the frames showed.
- **One small mislabel in video-1:** it calls the high-level return type `ChopTreeResult`; video-2 read the slide as `ChefResult`. Both agree the shape is `Promise<...Result>` with `success`/`ok`, `message`, and the item result. Not important.
- **"Q&A":** video-2 says about 8 minutes at the end are audience/announcement with no separate Q&A; video-1 and video-3 say there is no Q&A, only applause at 46:53. Agreed: no useful Q&A content.
- **Where the 10000x idea might come from:** all three say not this video. video-2 and video-3 point at the earlier New Collectives talk or a post. Nobody found a source with "10000x".

## Best quotes (agreed by all three)

- [11:13] "plugging in Claude code to the browser to look at the game environment as pure pixels and then click and play the game purely through clicking on coordinates."
- [11:36] "But you can see that actually it really sucks at this task."
- [11:40] "The guy keeps moving. It does not have very precise clicking."
- [12:04] "I was curious if I could take RuneScape and rearrange it a little bit to make it a lot more ergonomic for the language models to get a grip of."
- [13:02] "take this graphical client that's meant to speak images and key presses and restructure it so that it can also be viewed as structured data and it has a bunch of TypeScript functions to send these packets."
- [13:18] "now it's shape like code and this thing is insanely good at code and anything that's shape like code it's really good at."
- [14:08] "this very simple intervention and very thin TypeScript library was enough to have a lot more success."
- [15:04] "start with the most raw, powerful version of the tool because many times language models will just do a great job at using this."
- [15:22] "If it can be something that is like a file, use a file. If it can be a network request, use a network request."
- [15:49] "I just turned all them into markdown files and I put them in directories ... You don't have to do anything more complicated than that."
- [16:22] "start with something really minimal and then do runs, observe problems, and add things one at a time to fix real problems you've observed."
- [17:44] "No, you still have to do the actions. The SDK is not supposed to do everything for you."
- [19:14] "a nice async function, where it would kind of encode a whole action ... and it would return nice error codes, and you could await it."
- [19:31] "you could write code and play the game of Runescape with like 20% the lines of code as the very low-level packets."
- [19:45] "inspired by tools like Git ... the plumbing ... and then there's a nice porcelain layer on top ... you have both."
- [20:07] "agents love this kind of two-tiered approach, where if they need something, it's always there."
- [20:15] "I actually still ship a bug report function into the SDK ... this catches real bugs sometimes."
- [20:47] "they are writing a big chunk of code that can run for a really long time autonomously, and the language model is only there to kind of pop out when the other thing crashes."
- [22:33] "if you want AI to be better at something, that task is best expressed as writing a benchmark."
- [30:37] "Opus 5.5 scores 13 times higher on the benchmark ... Astra, which scores 17 times higher ... five times higher, but are also 40 times cheaper."
- [36:02] "AI makes automation infinite ... It's really a misnomer ... There's always a bottleneck."

## Takeaways for Buffy (short)

1. Do not drive Nick's workflow through pixels and clicks. Expose the same state as plain structured data and small named actions.
2. Give both a raw layer (exact state, exact commands) and a "porcelain" layer (one action that waits for the real effect and returns ok/error with proof).
3. Docs are just markdown files in folders.
4. Build with real runs: start small, watch Buffy fail, fix one real problem at a time, and sometimes say no to a lazy request ("a button that does Nick's whole job").
5. Let Buffy's own code/commands do the waiting; wake the model only when something changes or breaks.
6. Measure outcomes (jobs finished, time, cost), not clicks.
7. Do not claim "10000x"; the talk supports "much better than pixels-and-clicks", about 5x less code with the high-level layer, and large score/cost swings measured on a benchmark.

## What could not be obtained

- Official/edited subtitles (HTTP 429 from YouTube); auto captions were used.
- A recorded Q&A (the recording ends at applause; the last minutes are announcements).
- 1080p frames for tiny slide text (the video was downloaded at 640x360; OCR helped).
- Any source for the "10000x+" number.
