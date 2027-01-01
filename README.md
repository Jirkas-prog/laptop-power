<img src="docs/power.png" width="72" alt="Laptop Power icon">

# Laptop Power

**[Download for Windows x64](https://github.com/Jirkas-prog/laptop-power/releases/download/v2.8.0/LaptopPower-2.8.0-x64.msi)** · [Release notes](https://github.com/Jirkas-prog/laptop-power/releases/tag/v2.8.0) · [SHA-256](https://github.com/Jirkas-prog/laptop-power/releases/download/v2.8.0/LaptopPower-2.8.0-x64.msi.sha256) · [Jirka Hub](https://github.com/Jirkas-prog/jirka-store#readme)

In [Jirka Hub](https://github.com/Jirkas-prog/jirka-store), select **Install** or **Update** on the Laptop Power card. The dashboard uses the Microsoft Edge WebView2 Runtime.

**A native Windows monitor for battery life, chip power and SSD activity.**

Rust · Windows x64 · Czech and English · Published version 2.8.0

**2.8.0** · Battery draw charts now show sleep estimates as violet dashed lines. Select an interval to see the average power, duration and battery loss. CSV exports retain this information.

## Windows dashboard

The regular Windows build uses the card dashboard for live monitoring and saved comparisons. Hiding the window releases the WebView2 interface. The Rust monitor keeps recording in the tray. The separate preview uses temporary data.

The app hosts the card layout with WebView2. Rust reads the sensors and manages measurements, storage and tray commands. HTML, CSS, JavaScript and SVG are compiled into the executable. Opening the dashboard starts a WebView2 controller. Hiding the regular app in the system tray closes that controller. The app can use its native view if the WebView2 Runtime is unavailable.

Build an isolated live preview with `./build/release.ps1 -Preview -TestUI`. Run `tmp/ui-preview/LaptopPower-Preview.exe` beside the installed app. It measures the current laptop with its own in-memory session. Changes disappear on exit unless you explicitly export a file. Run the same executable with `--demo` for repeatable example data.

Select any of the four overview cards to change the chart. Choose **Compare tests** and click a mini chart to inspect individual samples on a larger plot. New saved tests retain timestamps relative to the test start and the corresponding power readings. Test reports still export summaries.

[User guide](docs/User%20Guide.txt) · [Reading a comparison](#compare-two-workloads) · [Building the app](#build-and-test)

![Overview showing battery draw, runtime, drive activity and the comparison control](docs/cards.png)

*The images use the built-in demo. They contain synthetic readings.*

## Explore the dashboard

The overview has four cards. Select the draw or chip card to switch the chart. The time selector changes the displayed interval. **More** opens live history for the selected metric. Missing readings leave gaps in the plot. Drive activity is a percentage of busy time.

Resize or maximize the window to see more detail. Hover over the navigation icons or use **Ctrl+K** to find a tool. Search accepts Czech text without accents. Press Enter to open a result or Esc to close the search.

The new interface uses the same sampling schedule.

## Appearance

**Settings → Appearance** follows Windows by default. Choose **Dark** for the navy dashboard, **Blue** for a pale blue dashboard or **Light** for a neutral header.

## Get started

1. Open `LaptopPower-2.8.0-x64.msi`.
2. Launch **Spotřeba notebooku** from Start or the desktop. Both shortcuts keep the original Czech name.
3. For English, select the last tab and choose **English**. Your language, appearance, sampling interval and preferred chart range are saved locally.
4. To measure whole-laptop battery draw, disconnect the charger. After 30 seconds the overview estimates remaining time using the recent mean.

When connected to external power, the overview separates the battery charging rate from chip power. Wall consumption requires an external meter. A dash means the corresponding sensor provided no valid value.

## Compare two workloads

### Save named tests

![Recorded power curves and average battery draw for two tests](docs/compare.png)

Open **Compare** to measure a workload you want to revisit. Try reading the same document twice with two screen brightness settings. Keep the same power source and use equal durations for the clearest comparison.

| Action | Result |
| --- | --- |
| **Start test** | Enter a name, then keep working. Choose 1, 3, 5, 15, 30 or 60 minutes. You can hide the window while the test runs. |
| **Save last** | Capture the selected duration from the live session after the fact. The button becomes available when the interval has continuous readings. |
| **Add CSV** | Save a summary of one complete session file, including supported older exports. |
| **A** or **B** | Pick a different saved result, rename it or remove it. Select the opposite test to swap. |
| **Export tests** | Save a spreadsheet report of the whole library, with the selected pair marked A and B. |

The first result becomes A. Later results replace the B selection and keep previous entries in the library. **Swap A / B** reverses the comparison. The table shows B minus A. Negative watts mean lower average power. CPU and GPU differences are in percentage points.

For battery tests, the runtime projection divides a shared full charge in Wh by each mean draw in W. It uses B's full capacity when available, falling back to A's. This projection assumes a steady workload. On external power, the comparison uses chip power and omits the runtime estimate. Mixed sources never produce a difference.

A test needs uninterrupted power readings from one source. A source change, a missing primary reading or a gap longer than 16 seconds invalidates the run. The timer saves the requested interval ending with the first reading after the deadline. Importing a session requires at least 30 seconds. Named summaries and A/B choices are saved separately from the rolling graph. Export a CSV to keep the original readings for a longer period.

### Quick three-minute check

Choose a repeatable task such as reading a document at a fixed brightness. Keep the power source unchanged.

| Stage | What to do | What to watch |
| --- | --- | --- |
| A | Let the task run for three minutes and select **Save baseline**. | The initial average stays fixed. |
| Change | Change a single variable, such as screen brightness. | Wait for the new load to settle. |
| B | Keep the same task running for another three minutes. | The second average updates with each reading. |
| Result | Read the difference, then select **Clear baseline** to repeat. | A negative difference indicates a reduction. Drive differences are in percentage points. |

On battery the comparison measures discharge. On external power it uses the chip meter. Changing power source interrupts the comparison window.

## Find the busiest programs

![CPU usage by application in a sample workload](docs/apps.png)

Open **Apps** and let two samples arrive. Select a column to rank programs. Click the arrows to page through the results. The **1-minute average** weights available intervals by duration and helps distinguish a sustained load from a short burst.

| Column | What it shows |
| --- | --- |
| Processes | Count of measured processes with the same executable name |
| CPU | Processor time divided by total logical processor capacity |
| GPU | Busiest engine after combining the program's processes on each engine |
| I/O | Data transferred through files, network connections and devices in MB/s. Bars scale to the busiest row. |

These readings help identify a candidate for a controlled battery test. They do not assign watts to individual programs. Process counters run while the tab is visible and require Windows Process V2. The short list is cleared when you hide the window or leave the tab. Program names never enter the session CSV.

## Follow the trend

![Measurement history with the metric and time range controls](docs/history.png)

Pick battery draw, charging power, chip power, CPU or GPU utilization, or a drive's busy time. Switch between 3 minutes, 15 minutes, 1 hour and 6 hours. The summary uses the selected time window.

- **Average** is weighted by elapsed time, even when the sampling interval changes.
- **Energy** is the integral of a power series in watt-hours. The selected series determines what the energy represents.
- **Observed** counts the time supported by readings. Missing values and gaps longer than 16 seconds interrupt integration.
- **Cycles**, **full capacity** and **design capacity** come from Windows when available.

### Read sleep estimates

On **Overview** or **History**, select **Battery draw**. A violet band marks a sleep interval. The dashed line shows the estimated average for that interval. Click the band to pin its estimate. The row below the chart shows the duration and energy loss for the whole interval, even if the current range shows only part of it.

Laptop Power checks for a recent Windows Modern Standby report after a sampling gap on battery. When Windows reports actual sleep, its battery loss in Wh divided by sleep time in hours gives the average in W. If that report is unavailable, the monitor can use the two readings around a sleep confirmed by system clocks or suspend and resume notifications. The second method can include a few seconds of awake time. A battery with coarse reporting may show no measurable drop.

Sleep estimates stay separate from measured averages, observed energy, runtime predictions, test results and component power. Restarts, charging and unconfirmed interruptions leave gaps. CSV exports containing sleep estimates include **Sleep_s** and **Sleep_Wh** on the first reading after each sleep.

![Sleep estimate on the battery draw chart using synthetic readings](docs/sleep.png)

### Pick up after a restart

Open **History → Previous chart** to review the graph saved before the last restart or upgrade. Use **Export CSV** for a permanent copy and **Back to live** to return. The live chart also includes recent readings from before the restart when they fit its six-hour window. A gap separates runs. Time spent with the app closed never counts toward watt-hours or runtime estimates.

![Previous chart and its separate CSV export](docs/recovered.png)

The monitor saves the first sample, then commits small batches about every 30 seconds. It also flushes pending readings on a normal exit, a Windows shutdown request or a suspend notification. A sudden interruption can lose the last uncommitted batch. If storage is unavailable, the dashboard and tray report a warning. Export the graph before exiting in that case.

### Inspect a spike or reopen a measurement

Click the graph to select a sample or choose **Find peak**. The marker shows the time and value. The bottom line gives the power source, CPU, GPU and chip reading at that instant. **Clear selection** restores the battery details. When maximum values tie, the latest sample wins.

Use **Open CSV** to review a session from Laptop Power 2.x, or its predecessor, version 1.2. **All** fits the recording across the graph. The shorter ranges end at the last reading. The filename replaces the live status while you review the file. **Back to live** restores your previous metric and range.

The viewer accepts original UTF-8 session exports up to six hours, 20,000 samples and 16 MB. It leaves live measurements and comparisons running separately. An invalid file leaves the previous view intact. Test reports and SSD timer summaries have no sample timeline and cannot be opened here.

## Inspect storage

![SSD state timers with active time and optional functional state tracking](docs/ssd.png)

Device states are sampled through Configuration Manager. D0 indicates an active device, while D3 is a low-power state. Brief transitions can occur between samples. Activity, throughput and power-state duration cannot be converted into reliable SSD wattage.

**Start F as admin** starts an optional real-time StorPort session for supported NVMe hardware. Windows prompts for elevation. Only the local trace helper uses elevated rights. The main window receives state changes through a local pipe. Closing the pipe stops the helper. No event log is written to disk.

## Make it yours

![Settings showing the language, appearance, sample interval, startup and tray choices](docs/settings.png)

Choose Blue, Light, Dark or System. Auto sampling runs every five seconds in the window and every ten seconds in the tray. Fixed intervals of 2, 5 and 10 seconds are available. On a new installation, **Start with Windows** launches the monitor silently at sign-in. **Close to tray** keeps monitoring when you close the window. Both settings start enabled. Upgrades preserve your choices.

Look for the mint leaf with a lightning bolt near the clock or in the overflow menu. Hover to see battery level, power in watts and test progress. Left-click to open the window. Right-click to open the overview, view history, export readings, change settings or select **Exit**. Exiting stops monitoring for this session and leaves your startup choice in place. Minimize or press Escape to hide the window.

### Files and privacy

| Location | Contents |
| --- | --- |
| `%LOCALAPPDATA%\Programs\LaptopPower` | Executable and English guide |
| `%LOCALAPPDATA%\LaptopPower\settings.json` | Local preferences |
| `%LOCALAPPDATA%\LaptopPower\tests.json` | Named test summaries and selected pair |
| `%LOCALAPPDATA%\LaptopPower\state.redb` | Recovery copies of preferences and saved tests |
| `%LOCALAPPDATA%\LaptopPower\readings.redb` | Rolling sensor readings for the six-hour graph |
| Current process | Quick comparison baseline, active test, SSD timers and process activity |
| Folder selected at export | UTF-8 CSV with a semicolon separator and decimal point |

Valid JSON remains compatible with earlier versions. On first read and after saves, the app keeps a local recovery copy. The database supplies a fallback if a document is damaged or missing. No program names or process counters enter either database. Keep backups private because they can contain test names, timestamps and device readings.

For a separate backup, exit the app and copy the data folder. To clear only the rolling graph, exit and remove `readings.redb` from that folder. Named tests remain available. Exports that span restarts include a **Restart** column. A value of 1 starts a new run, even if the gap was shorter than 16 seconds.

**Export CSV** keeps a separate copy of the displayed graph when reviewing a previous run. The SSD tab exports state durations for each drive. Compare exports saved test summaries. The other tabs and tray menu export session samples. The original measurement column names are retained for spreadsheet compatibility. Session files include power source, charging watts, capacity, cycle count and elapsed seconds. The elapsed column preserves subsecond intervals across system clock changes. Older files use their timestamps, keeping the final reading for duplicate times.

## Build and test

Use Windows x64 with Rust stable, rustfmt, Clippy, PowerShell 7, Windows SDK resource tools, the .NET Framework 4 x64 resource converter and WiX v4. Put the tools on PATH or set `RC_EXE` and `WIX_EXE` to their full paths. On GNU toolchains with non-ASCII paths, use an ASCII Cargo target directory and sysroot.

```powershell
# Add the locked Microsoft loader to PATH for standalone GNU test runs.
$metadata = cargo metadata --format-version 1 --locked --filter-platform x86_64-pc-windows-gnu | ConvertFrom-Json
$manifest = ($metadata.packages | Where-Object name -eq 'webview2-com-sys').manifest_path
$env:PATH = "$(Split-Path $manifest)\x64;$env:PATH"
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
# Optional hardware check on a Windows machine with Process V2
cargo test --locked live_process_counters -- --ignored --nocapture
# A one-minute timer check using the current power source
cargo test --locked live_timed_comparison -- --ignored --nocapture
.\build\release.ps1 -TestUI
```

With a populated Cargo cache, add `-Offline` to the build command. The WebView2 integration test needs a Windows desktop session with the WebView2 Runtime installed. It exercises six screens in both languages in a hidden window, checks resizing, search, charts and selection, reads a live sensor sample without saving it and waits for the private browser process to exit. Set `LP_CAPTURE` to an output folder to save screenshots of synthetic data. The installer check verifies the executable, loader and user guide before writing the checksum.

| Directory | Purpose |
| --- | --- |
| `src/` | Win32 UI, sensor worker, calculations, SSD tracing and exports |
| `build/` | Icon sources, resources, packaging and UI tests |
| `installer/` | Per-user WiX package |
| `docs/` | English guide and demo screenshots |
| `tmp/` | Local build checks, test outputs and logs |
| `archive/` | Local backups and retired releases |
| `dist/` | Current MSI and SHA-256 checksum |

The last three directories stay outside Git. No network service or driver installation is needed for routine monitoring.

## Install, update or remove

The MSI installs for the current Windows user. The installer and application are unsigned. Windows may show an unknown publisher warning. Download both files from this release and compare the checksum before running the installer. In PowerShell, open the folder containing the two files and run the following command.

```powershell
$msi = 'LaptopPower-2.8.0-x64.msi'
$expected = (Get-Content -LiteralPath "$msi.sha256" -Raw).Split(' ')[0]
if ((Get-FileHash -LiteralPath $msi -Algorithm SHA256).Hash -ne $expected) {
    throw 'The downloaded file differs from the release.'
}
```

When upgrading from a version that only kept the graph in memory, export a CSV before quitting that version. Subsequent upgrades reuse the local databases. Close the app using **Exit** in the tray, then run the new MSI with the same Windows account. To remove the app, open **Settings → Apps → Installed apps** and choose **Laptop Power**.

## Project and credits

The [release checklist](docs/RELEASING.md) explains how to verify a build and update its Store listing. Screenshots use the built-in demo and the app icon comes from this project's [icon source](build/icon.ps1). The project does not specify a separate open-source license for its own code or artwork. Dependencies retain their [original licenses](THIRD-PARTY-NOTICES.txt).
