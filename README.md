# Ez2Convert

A lightweight, offline file converter for macOS. Drag a file in, pick a format, convert.

Built with Rust and Tauri. The app is about 5.6 MB.

## Features

- Drag and drop only, with a progress bar
- Fully local: no network access, no telemetry, no uploads
- Images, audio and video through ffmpeg, using maximum quality settings
- MKV, MP4, M4V and MOV targets copy compatible streams instead of re-encoding
- Documents through macOS textutil (txt, html, docx, odt, rtf, doc)
- HEIC and PDF through sips
- CSV and XLSX spreadsheets
- Markdown and EPUB if Pandoc is installed

Converting from one lossy format to another cannot be lossless. Use a lossless source where you can.

## Requirements

- macOS (built and tested on an Intel Mac running Sequoia)
- ffmpeg, required for images, audio and video: `brew install ffmpeg`
- Pandoc, optional, only for Markdown and EPUB: `brew install pandoc`

## Build from source

You need Rust and the Tauri CLI (`cargo install tauri-cli --version "^2"`).

    cd src-tauri
    cargo tauri build

The app is created at `src-tauri/target/release/bundle/macos/Ez2Convert.app`. Copy it to your Applications folder.

The app is unsigned and not notarized. If macOS blocks it, right-click it and choose Open.

## Security notes

- No network access. The content security policy blocks remote content.
- External tools are only run from /opt/homebrew/bin, /usr/local/bin and /usr/bin
- Output formats are restricted to an allowlist, and existing files are never overwritten
- Spreadsheets over 100 MB are rejected
- Only convert files you trust. Tools like ffmpeg can have parsing bugs, so keep them updated.
- XLSX to CSV writes cell text as it is. Cells starting with = + - or @ may be treated as formulas when the CSV is opened in a spreadsheet app. CSV to XLSX never writes formulas.

## License

MIT
