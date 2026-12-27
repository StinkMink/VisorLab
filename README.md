# Visor Lab 0.8.0 — Dataset ZIP loader (source prototype)

## Build
Install stable Rust (MSVC) and Microsoft C++ Build Tools on Windows. From the extracted project directory:

```powershell
cargo test
cargo build --release
.\target\release\visor-lab.exe
```

Run from the project directory so relative paths resolve. Windows Graphics Capture requires a compatible Windows version. This prototype has not been compiled or tested on Windows.

## Dataset
The loader reads `Dataset/CharacterDatabase-filtered.zip` directly, using the `manifest.json` sample labels and image paths. It does not extract files or change the archive. Copy the archive from the repository's `Dataset` folder into this project's `Dataset` folder before running; the binary archive is not bundled in this particular source package. The corrected hero metadata remains in `data/hero-metadata.json`.

At startup the app attempts to load the dataset. Use Load / reload portraits after replacing it. The path field also supports the legacy `data/portraits/<exact hero key>/*.png` directory. The status reports loaded templates and distinct heroes, and warnings for unknown labels or unreadable images. Recognition requires at least two distinct labels. No live recognition is enabled automatically.

## Recognition
Start Overwatch, start preview, freeze a scoreboard frame and draw Friendly portrait or Enemy portrait regions. Save the profile. Enable live recognition and resume preview. Select a region to inspect best and runner-up distances. Lower distance is better; tune max distance, minimum margin and stable samples against real captures. Recognition is grayscale 32×32 mean absolute error, not a trained classifier. A label must match an exact metadata key. UI scaling, crop framing and visual effects can affect accuracy. D.Va and D.Mon pilot forms are separate labels. No ultimate-charge tracking yet.

Dataset Studio and Hero Editor remain separate tools. No GitHub changes were made for this milestone.
