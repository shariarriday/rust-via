# Claude Code and Codex usage monitor

The **Claude and Codex limits** [plugin](plugins.md) shows how much of the limits is used, on the
light bar. It is off by default; turn it on in the **Live lights** tab. The browser demo shows sample
values without configuring either tool. The card shows real readings on a stock NUT65 too. The
physical strip requires the [updated firmware add-on](../firmware/nut65/README.md).
The app checks for support and never flashes firmware.

## Choose what to display

- **Claude Code** or **Codex** uses the whole strip for one provider.
- **Claude and Codex side by side** keeps Claude on the left and Codex on the right. A missing provider leaves
  its half empty. If neither has a reading, the bar is free for other plugins or returns to normal.
- **Whichever is in use** matches `claude`, `claude-code`, `codex` or `codex-desktop`, ignoring
  case and the Windows `.exe` suffix. A terminal, browser or editor does not identify the
  tool inside it. The most recently updated active task hook is the fallback, including on
  Wayland where app detection is unavailable. Otherwise the bar is free.
- **Primary limit** and **Secondary limit** use the provider's two quota windows. Claude's
  are five hours and seven days. Codex supplies its own windows. Reset times are local.
  The meter can fill as usage grows or shrink as quota runs out. Warning and critical
  thresholds always refer to percentage **used**. Defaults are 70% and 90%.
- **Task progress** shows movement while a turn is active. A tool can supply an actual
  completion percentage. The app makes no estimate from elapsed time or tokens.

Changes apply by themselves, and monitoring continues in the tray. The bar returns to normal while
paused, when the plugin is turned off, when the reading expires, and on exit. Settings live with
those of the other [plugins](plugins.md). The keyboard's saved lighting is never changed by usage
updates.

## Connect the providers

**Codex quota.** Install the Codex CLI on the desktop app's PATH and sign in with ChatGPT.
Restart rust-via after changing PATH. Every two minutes while Codex quota is selected, a
worker starts `codex app-server`, initializes stdio and calls
[`account/rateLimits/read`](https://developers.openai.com/codex/app-server/#6-rate-limits-chatgpt).
It uses the Codex bucket when present. The CLI may contact OpenAI. It needs no new
conversation or model request. A failed query clears the previous reading.

**Claude Code quota.** Expand **Connect Claude Code and Codex**. Choose
`~/.claude/settings.json` and merge the `statusLine` property from the desktop example.
The [status line](https://code.claude.com/docs/en/statusline) supplies rate limits
on eligible subscriptions after a response. Either window can be absent. The helper prints
a short summary. If you already have a status line, keep your current command and pass a
copy of its JSON input to `rust-via --usage claude status` from your script, discarding
the helper's output. Avoid adding two `statusLine` properties.

**Activity for either provider.** Merge the example's `hooks` into
[Claude Code settings](https://code.claude.com/docs/en/hooks) or
[Codex hooks.json](https://developers.openai.com/codex/hooks/) as appropriate.
Keep any other entries for the same events. Review and trust the exact new hooks using
`/hooks` in Codex. Start a fresh session. The examples mark a turn busy on
`UserPromptSubmit` and clear it on `Stop`, `SessionEnd`, Codex `Interrupt` or Claude
`StopFailure`. A missing end signal expires after one hour. One activity reading is
kept per provider, so concurrent turns in the same provider share the latest update.

**Progress from scripts.** Use your installed executable path in place of `rust-via`.
Each command exits without opening the desktop window. Substitute either provider name.

```sh
rust-via --usage claude busy
rust-via --usage codex 60
rust-via --usage claude done
rust-via --usage codex done
```

The app never edits provider configuration. The hooks you install remain active until
you remove them. With the plugin off rust-via stops reading the files and querying Codex.
Remove the added entries to stop the helpers as well.

## Data and device behaviour

The Claude helper saves only rounded percentages and timestamps in `~/.rust-via/claude.json`.
Task commands store only time and progress in `claude-task.json` or `codex-task.json` there.
Codex quota stays in memory. The monitor reads no transcripts or credential files. Readings
are discarded at reset or after 15 minutes without a fresh quota sample.

The plugin looks for changes every 500 ms. [Lights](architecture.md#lights) sends a new
[drawing](via-protocol.md#drawing-on-the-bar) on change and renews it while visible. Provider I/O
happens outside the keyboard and key processing locks. Sample data shows only in demo mode.
