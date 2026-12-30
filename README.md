<img src="docs/power.png" width="72" alt="Laptop Power icon">

# Laptop Power

**[Download for Windows x64](https://github.com/Jirkas-prog/laptop-power/releases/download/v2.4.0/LaptopPower-2.4.0-x64.msi)** · [Release notes](https://github.com/Jirkas-prog/laptop-power/releases/tag/v2.4.0) · [SHA-256](https://github.com/Jirkas-prog/laptop-power/releases/download/v2.4.0/LaptopPower-2.4.0-x64.msi.sha256) · [Jirka Store](https://github.com/Jirkas-prog/jirka-store#readme)

**A native Windows monitor for battery life, chip power and SSD activity.**

Rust · Windows x64 · Czech and English · Per-user MSI · Version 2.4.0

[User guide](docs/User%20Guide.txt) · [Reading a comparison](#compare-two-workloads) · [Building the app](#build-and-test)

![Overview showing battery draw, runtime, drive activity and the comparison control](docs/overview.png)

*The images use the built-in demo. They contain synthetic readings.*

## Appearance

**Settings → Appearance** follows Windows by default. Choose **Dark** for the navy dashboard, **Blue** for a light dashboard with a blue header or **Light** for a neutral header.

![Battery and drive readings in dark mode](docs/dark.png)

## Get started

1. Open `LaptopPower-2.4.0-x64.msi`.
2. Launch **Spotřeba notebooku** from Start or the desktop. Both shortcuts keep the original Czech name.
3. For English, select the last tab and choose **English**. Your language, appearance, sampling interval and preferred chart range are saved locally.
4. To measure whole-laptop battery draw, disconnect the charger. After 30 seconds the overview estimates remaining time using the recent mean.

When connected to external power, the overview separates the battery charging rate from chip power. Wall consumption requires an external meter. A dash means the corresponding sensor provided no valid value.

## Compare two workloads

### Save named tests

![Compare shows two saved workloads, their average power, CPU and GPU load, and a common-capacity runtime estimate](docs/compare.png)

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

A test needs uninterrupted power readings from one source. A source change, a missing primary reading or a gap longer than 16 seconds invalidates the run. The timer saves the requested interval ending with the first reading after the deadline. Importing a session requires at least 30 seconds. Only the named summaries and A/B choices persist. Keep the original session CSV to inspect individual samples.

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

![Apps sorted by the busiest GPU engine with a one-minute average](docs/apps.png)

Open **Apps** and let two samples arrive. Select a column to rank programs. Click the arrows to page through the results. The **1-minute average** weights available intervals by duration and helps distinguish a sustained load from a short burst.

| Column | What it shows |
| --- | --- |
| Processes | Count of measured processes with the same executable name |
| CPU | Processor time divided by total logical processor capacity |
| GPU | Busiest engine after combining the program's processes on each engine |
| I/O | Data transferred through files, network connections and devices in MB/s. Bars scale to the busiest row. |

These readings help identify a candidate for a controlled battery test. They do not assign watts to individual programs. Process counters run while the tab is visible and require Windows Process V2. The short list is cleared when you hide the window or leave the tab. Program names never enter the session CSV.

## Follow the trend

![History showing a fifteen-minute battery draw graph, summary statistics and battery capacity](docs/history.png)

Pick battery draw, charging power, chip power, CPU or GPU utilization, or a drive's busy time. Switch between 3 minutes, 15 minutes, 1 hour and 6 hours. The summary uses the selected time window.

- **Average** is weighted by elapsed time, even when the sampling interval changes.
- **Energy** is the integral of a power series in watt-hours. The selected series determines what the energy represents.
- **Observed** counts the time supported by readings. Missing values and gaps longer than 16 seconds interrupt integration.
- **Cycles**, **full capacity** and **design capacity** come from Windows when available.

### Inspect a spike or reopen a measurement

Click the graph to select a sample or choose **Find peak**. The marker shows the time and value. The bottom line gives the power source, CPU, GPU and chip reading at that instant. **Clear selection** restores the battery details. When maximum values tie, the latest sample wins.

Use **Open CSV** to review a session from Laptop Power 2.0 through 2.3, or its predecessor, version 1.2. **All** fits the recording across the graph. The shorter ranges end at the last reading. The filename replaces the live status while you review the file. **Back to live** restores your previous metric and range.

The viewer accepts original UTF-8 session exports up to six hours, 20,000 samples and 16 MB. It leaves live measurements and comparisons running separately. An invalid file leaves the previous view intact. Test reports and SSD timer summaries have no sample timeline and cannot be opened here.

## Inspect storage

![SSD state timers with active time and optional functional state tracking](docs/ssd.png)

Device states are sampled through Configuration Manager. D0 indicates an active device, while D3 is a low-power state. Brief transitions can occur between samples. Activity, throughput and power-state duration cannot be converted into reliable SSD wattage.

**Start F as admin** starts an optional real-time StorPort session for supported NVMe hardware. Windows prompts for elevation. Only the local trace helper uses elevated rights. The main window receives state changes through a local pipe. Closing the pipe stops the helper. No event log is written to disk.

## Make it yours

![Settings showing the language, appearance, sample interval, startup and tray choices](docs/settings.png)

Choose Blue, Light, Dark or System. Auto sampling runs every five seconds in the window and every ten seconds in the tray. Fixed intervals of 2, 5 and 10 seconds are available. On a new installation, **Start with Windows** launches the monitor silently at sign-in. **Close to tray** keeps monitoring when you close the window. Both settings start enabled. Upgrades preserve your choices.

Look for the blue lightning bolt near the clock or in the overflow menu. Hover to see battery level, power in watts and test progress. Left-click to open the window. Right-click to open the overview, view history, export readings, change settings or select **Exit**. Exiting stops monitoring for this session and leaves your startup choice in place. Minimize or press Escape to hide the window.

### Files and privacy

| Location | Contents |
| --- | --- |
| `%LOCALAPPDATA%\Programs\LaptopPower` | Executable and English guide |
| `%LOCALAPPDATA%\LaptopPower\settings.json` | Local preferences |
| `%LOCALAPPDATA%\LaptopPower\tests.json` | Named test summaries and selected pair |
| Current process | Rolling history, baseline and SSD timers |
| Folder selected at export | UTF-8 CSV with a semicolon separator and decimal point |

Export the session before exiting if you want to keep the graph. The SSD tab exports state durations for each drive. Compare exports saved test summaries. The other tabs and tray menu export session samples. The original measurement column names are retained for spreadsheet compatibility. Session files include power source, charging watts, capacity, cycle count and elapsed seconds. The elapsed column preserves subsecond intervals across system clock changes. Older files use their timestamps, keeping the final reading for duplicate times.

## Build and test

Use Windows x64 with Rust stable, rustfmt, Clippy, PowerShell 7, Windows SDK resource tools, the .NET Framework 4 x64 resource converter and WiX v4. Put the tools on PATH or set `RC_EXE` and `WIX_EXE` to their full paths. On GNU toolchains with non-ASCII paths, use an ASCII Cargo target directory and sysroot.

```powershell
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
# Optional hardware check on a Windows machine with Process V2
cargo test --locked live_process_counters -- --ignored --nocapture
# A one-minute timer check using the current power source
cargo test --locked live_timed_comparison -- --ignored --nocapture
.\build\release.ps1 -TestUI
```

With a populated Cargo cache, add `-Offline` to the release command. The UI test exercises both languages, the settings switches, the comparison, process ranking, named tests, A/B swapping, chart selection, CSV export and reopening, and the icon sizes at the current display scale in an isolated demo. The packaging script extracts the MSI and checks the executable and guide against the originals before writing a SHA-256 sidecar.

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
$msi = 'LaptopPower-2.4.0-x64.msi'
$expected = (Get-Content -LiteralPath "$msi.sha256" -Raw).Split(' ')[0]
if ((Get-FileHash -LiteralPath $msi -Algorithm SHA256).Hash -ne $expected) {
    throw 'The downloaded file differs from the release.'
}
```

Export your current session first. The live chart history is held in memory. Close the app using **Exit** in the tray, then run the new MSI with the same Windows account. To remove the app, open **Settings → Apps → Installed apps** and choose **Laptop Power**.

## Project and credits

The [release checklist](docs/RELEASING.md) explains how to verify a build and update its Store listing. Screenshots use the built-in demo and the app icon comes from this project's [icon source](build/icon.ps1). The project does not specify a separate open-source license for its own code or artwork. Dependencies retain their [original licenses](THIRD-PARTY-NOTICES.txt).
