# Claude Code and Codex usage monitor

**Lighting → Usage monitor** is off by default. Try **Split** in the browser demo to see
sample values without configuring either tool. The desktop app can preview real readings on a
stock NUT65. The physical strip requires the [updated firmware add-on](../firmware/nut65/README.md).
The app checks for support and never flashes firmware.

## Choose what to display

- **Claude Code** or **Codex** uses the whole strip for one provider.
- **Split** keeps Claude on the left and Codex on the right. A missing provider leaves
  its half empty. If neither has a reading, normal lighting returns.
- **Follow active app** matches `claude`, `claude-code`, `codex` or `codex-desktop`, ignoring
  case and the Windows `.exe` suffix. A terminal, browser or editor does not identify the
  tool inside it. The most recently updated active task hook is the fallback, including on
  Wayland where app detection is unavailable. Otherwise the bar returns to normal.
- **Primary limit** and **Secondary limit** use the provider's two quota windows. Claude's
  are five hours and seven days. Codex supplies its own windows. Reset times are local.
  The meter can fill as usage grows or shrink as quota runs out. Warning and critical
  thresholds always refer to percentage **used**. Defaults are 70% and 90%.
- **Task progress** shows movement while a turn is active. A tool can supply an actual
  completion percentage. The app makes no estimate from elapsed time or tokens.

Select **Save monitor** and switch apps. Monitoring continues in the tray. The bar returns
to normal while profiles rest or pause, when you save **Off**, when the reading expires,
and on exit. Settings live in `usage.json` beside `profiles.json` on the computer.
The keyboard's saved lighting is never changed by usage updates.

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
you remove them. With monitoring off rust-via stops reading the files and querying Codex.
Remove the added entries to stop the helpers as well.

## Data and device behaviour

The Claude helper saves only rounded percentages and timestamps in `~/.rust-via/claude.json`.
Task commands store only time and progress in `claude-task.json` or `codex-task.json` there.
Codex quota stays in memory. The monitor reads no transcripts or credential files. Readings
are discarded at reset or after 15 minutes without a fresh quota sample.

The service checks for changes every 500 ms. It sends a new [overlay](via-protocol.md#temporary-progress-overlay)
on change and renews it every two seconds while visible. Firmware expires the overlay after
six seconds without a refresh, even if the host crashes. Provider I/O happens outside the
keyboard and key processing locks. The preview uses sample data only in demo mode.
