# NotchGlide — Fix a mouse wheel that jumps in the opposite direction on Windows

[Español](README.es.md) · Windows x64 · Rust · Win32

**Scrolling down, but the page jumps up for a tick?** NotchGlide is a small Windows utility for mouse wheel bounce, also called scroll wheel jitter or random reverse scrolling. It uses the first tick to set the direction and corrects wrong-way ticks until you stop scrolling for **500 ms**.

**Download for Windows x64** · In [Releases](https://github.com/Martin5328/notchglide/releases/latest), choose `NotchGlide-0.3.0-windows-x64.zip`. Extract it and double-click `NotchGlide.exe` to try it for this session. No Rust installation, account or extra mouse driver is needed. The executable is unsigned. [How to stop it](#controls) · [Build from source](#build)

![A mouse sends down, up, down, up, down. NotchGlide outputs five downward ticks.](assets/cover.png)

## Is this the right fix for my mouse?

| What you notice | What to try |
|---|---|
| You roll the wheel steadily down, yet a line occasionally jumps up in several apps. | Try NotchGlide with the default 500 ms timeout. This is the symptom it targets. |
| A filter that drops bad ticks makes long pages feel slow to scroll. | Try direction correction. It keeps the magnitude of ordinary wheel ticks, including those that arrived backward. |
| You alternate up and down quickly when reading code or editing a document. | Try 300 ms or enable `smart_reverse`. With the default lock, a quick intentional reversal can go the wrong way. |
| One physical notch produces several events. | A filter that drops duplicate events may fit better. Converting extra pulses can scroll too far. |
| Every scroll goes the wrong way, or the wheel produces no events at all. | Check scroll direction settings or the hardware. NotchGlide follows the first tick and needs input to work. |

## What happens to a backward tick?

Suppose five evenly spaced wheel events arrive 80 ms apart. The third one has the wrong sign.

| Method | Result | Delivered ticks |
|---|---|---|
| Unfiltered mouse input | ↓ ↓ ↑ ↓ ↓ | 5, including a jump |
| Discard the opposite tick | ↓ ↓ · ↓ ↓ | 4 |
| **NotchGlide, default mode** | **↓ ↓ ↓ ↓ ↓** | **5 in the intended direction** |

This is a worked example, not a performance comparison. The first tick goes through immediately. Every processed tick, including a corrected one, restarts the timer. Pointer movement and clicks do not extend it. At 499 ms an opposite tick is corrected. After at least 500 ms of wheel inactivity it starts a new sequence.

**Can the first tick be wrong?** Yes. If the very first pulse is wrong, the default filter can repeat the mistake. Set `first_guard=true` to let ticks two and three overturn it from tick three onward. Already delivered ticks cannot be recalled.

## Controls

Close other wheel filters before starting. NotchGlide runs in the background without a tray icon. Look for `NotchGlide.exe` in Task Manager. In PowerShell, open the extracted folder and run one command at a time.

```powershell
.\NotchGlide.exe --toggle     # Pause or resume for a direct comparison
.\NotchGlide.exe --quit       # End this session without uninstalling
.\NotchGlide.exe --install    # Optional. Install and start at sign-in
```

Installation copies the program to `%LOCALAPPDATA%\NotchGlide`, starts it and registers it for your Windows account. Existing settings are kept. When installed, quitting leaves the next sign-in enabled. If you only tried the app temporarily, quit it and delete the extracted folder.

## How to test the fix

1. On a long page, turn the wheel slowly in one direction. Watch for a brief jump in the opposite direction.
2. Pause the filter with `--toggle`, repeat the movement, then resume with the same command. Try another app to rule out page-specific behavior.
3. After installation, use `--stats` and open `%LOCALAPPDATA%\NotchGlide\stats.txt`. The `sent` counter counts corrected events accepted by Windows. It cannot tell whether a reversal was intentional.

## Settings

After installation, edit the file below. Save and close Notepad before restarting the installed copy.

```powershell
$app = "$env:LOCALAPPDATA\NotchGlide\NotchGlide.exe"
notepad "$env:LOCALAPPDATA\NotchGlide\config.txt"
# After saving the file, restart the installed copy
& $app --install
```

| Setting | Default | When to change it |
|---|---|---|
| `timeout_ms` | 500 | Try 300 for quicker turns or 700 for slower scrolling. Range 10–60000 ms. |
| `mode` | idle | `first` measures from the first tick and can change direction during a long scroll. |
| `smart_reverse` | false | Set to true to switch on consecutive opposite ticks. |
| `reverse_threshold` | 3 | Number of consecutive opposite ticks required with smart reversal, from 2 to 20. |
| `first_guard` | false | Switch on tick three if ticks two and three both contradict the first. Earlier ticks stay as delivered. |
| `hotkey` | false | Enable Ctrl + Alt + F10 to pause and resume if the shortcut is available. |
| `auto_recover` | true | Try to renew the mouse hook after a minute-long interval without mouse events. |
| `debug` | false | Write wheel events to `scroll.log` while diagnosing an issue. |

## Scope and privacy

The program uses a Windows mouse hook and sends corrected vertical wheel events through `SendInput`. All devices producing those events share one direction lock, including some touchpads. Horizontal scrolling is unchanged. Games and elevated applications may ignore synthetic events.

Processing stays on the PC. The program makes no network requests. Run `--stats` to request a snapshot in `%LOCALAPPDATA%\NotchGlide\stats.txt`. Counters reset when the process restarts. If reporting a problem, include the mouse model, Windows version, settings and a short example of raw and expected directions.

## Uninstall

Run the command from the extracted ZIP folder. This removes the sign-in entry, installed copy, settings and diagnostic files. Copy your settings first if you want to keep them.

```powershell
.\NotchGlide.exe --uninstall
```

## Build

Use the stable Rust MSVC toolchain and Visual Studio C++ Build Tools with Windows SDK on Windows x64.

```powershell
cargo fmt --check
cargo test --locked
cargo build --release --locked
```

The executable is in `target\release\NotchGlide.exe`. The direction algorithm and its tests are in [src/filter.rs](src/filter.rs).


The `readme_example` test reproduces the five ticks above. The `classic_matches_original_for_all_short_patterns` test exercises 65,536 synthetic eight-tick sequences with gaps of 499 and 500 ms. These checks cover the algorithm. Real-world results depend on the wheel fault.
