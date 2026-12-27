# Visor Lab 0.6.0

Windows capture and region editing prototype with an external hero metadata database.

## Build
Install Rust and Microsoft C++ Build Tools on Windows. From the repository root run `cargo run --release`. The Windows capture backend requires a compatible Windows version. This release has not been compiled or tested on Windows.

## Hero database
The app loads `data/hero-metadata.json` at startup relative to the working directory. Edit the path in the sidebar and click Load / reload database to use another file. Failed reloads retain the previous database. Format version 1 is supported. The hero selector displays ultimate names, costs and passive charge rates. D.VA and D.MON pilot entries remain separate. Replace the JSON to update metadata without rebuilding the app.

The database is for metadata only; automatic hero recognition and ultimate tracking are not implemented in this release. Portrait matching and OCR integration remain future work.

## Capture and regions
Start Overwatch and start the game preview. Freeze the current frame or use the delayed scoreboard capture. Draw regions or select existing regions to move, resize, duplicate and distribute them. Save and load profiles explicitly. Existing 0.5.0 profiles remain compatible. Borderless capture is optional and depends on Windows permissions. Minimized or exclusive-fullscreen games may stop updating.

Run `cargo test` to check database parsing and validation.