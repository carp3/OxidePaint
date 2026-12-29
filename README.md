<p align="center"><img src="assets/icon.png" width="128" alt=""></p>

# OxidePaint

The classic late-90s Paint, rebuilt for macOS in Rust with AppKit. A hobby project, made for fun.

![OxidePaint](docs/screenshot.png)

The menus are inside the window, the title bar has its three little buttons, and every tool, dialog, menu and
status bar text is where it used to be. Lines, shapes and brushes were compared with the original pixel by pixel.

## Install

Download the DMG from the [releases page](https://github.com/carp3/OxidePaint/releases), open it and drag OxidePaint
to Applications. It needs macOS 12 or later and runs on Apple silicon and Intel.

## What is different

- **Open, Save, Print and Page Setup** use the macOS panels.
- **About** and **Help** are our own.
- **File formats:** it opens every picture macOS can read, and saves BMP (monochrome, 16 colors, 256 colors, 24-bit),
  PNG, JPEG and GIF.
- **Shortcuts:** both Control and Command work. Option opens the menus, like Alt did.
- **Text:** the font list is whatever macOS has. Every keyboard layout and input method works, right-to-left and joined
  scripts are arranged properly, and letters missing from a font are borrowed from another. Text is smooth. The last
  button of the Fonts toolbar brings back the old pixel look.

Undo goes back three steps, exactly like the original.

## Build

You need [Rust](https://rustup.rs) 1.88 or later and the Xcode command line tools.

```bash
cargo run --release
```

`packaging/macos/bundle.sh` builds `target/OxidePaint.app`.

`cargo test` runs the tests. The whole program apart from the window layer (`src/mac`) draws into plain memory, so
`cargo run --example shot -- some/folder` can render every window and dialog without opening any.

## License

[MIT](LICENSE). OxidePaint is an independent project and is not affiliated with or endorsed by Microsoft.
