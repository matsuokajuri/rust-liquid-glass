# Liquid Glass in Rust

A port of [liquid-glass](https://github.com/bilalgursen/liquid-glass) by Bilal Abdullah Gürşen (MIT) to Rust and wgpu. It follows the original TypeScript and GLSL line by line and keeps every number as it is.

原项目 [liquid-glass](https://github.com/bilalgursen/liquid-glass)（作者 Bilal Abdullah Gürşen，MIT）的 Rust 复刻版：逐行移植，数值一个不改，用 wgpu 绘制。

## Using it

The documentation of the crate has a whole example (`cargo doc --open`); in short: a component is told what the user does, moved on once a frame, and paints itself into a list, over whatever the app has painted there. That is what the glass bends. `Painter` draws the list with your own wgpu device.

Every component can be tried in one window:

```sh
cargo run --release --example gallery
```

`F2` turns it light or dark, `--sheet NAME` opens one sheet, `--picture FILE.png` saves a picture of it instead of opening the window. What is on a sheet is written in `examples/gallery/sheets/`, which is also the place to see how a component is used.

Needs Rust 1.92 and a GPU that wgpu 30 draws with (Direct3D 12, Vulkan or Metal). It has been run on Windows only.

## How it is checked

The same input at the same times goes to the original website and to this crate. Both stand still between frames, so that each frame can be compared:

* the parameters given to the shader, and the place and size of every box: off when they differ by more than 0.0002;
* the pixels, at two device pixels per CSS pixel, in both themes: how far apart they are on average, and at most, of 255; and how many of them are more than 4 apart.

Text is not part of the port: a label is a picture its caller draws, so how its letters look is up to the caller's text renderer. Labels are left out on both sides when pixels are compared.

## Components

The code of every component is here. A component without numbers has not been measured to the end, and is not said to match.

| Component | Parameters | Pixels, dark: mean (most) | Pixels, light: mean (most) | More than 4 apart |
| --- | --- | --- | --- | --- |
| Button | 1475 draws, 0 off; 14808 boxes, 0 off | 0.019 (4) | 0.027 (7) | 0.00 % |
| Action Button | being measured | | | |
| Button Group | being measured | | | |
| Tabs | being measured | | | |
| Tab Bar | being measured | | | |
| Badge | being measured | | | |
| Slide to Confirm | being measured | | | |
| Slider | being measured | | | |
| Switch | being measured | | | |
| Checkbox | being measured | | | |
| Select | being measured | | | |
| Dropdown Menu | being measured | | | |
| Popover | being measured | | | |
| Menu | being measured | | | |
| Search | being measured | | | |
| Card | being measured | | | |
| Dialog | being measured | | | |
| Toast | being measured | | | |
| Input | being measured | | | |
| Accordion | being measured | | | |
| Date Reel | being measured | | | |
| Carousel | being measured | | | |
| Sweep | being measured | | | |

## What is not the same

* Letters: see above.
* A rounded box with a CSS shadow: the browser draws the shadow from a small picture it stretches, which is up to 6 of 255 off a true blur. That is not copied.

## Where the original takes things from

The original says in its source what it owes to others. The same goes for this port, which keeps the notices it found there: [unzoid/liquid-glass](https://github.com/unzoid/liquid-glass) (the frosted material, the motion of the Tab Bar), [Glass-HQ/liquid-glass](https://github.com/Glass-HQ/liquid-glass), [Liquid Glass Studio](https://github.com/iyinchao/liquid-glass-studio) (the fusion of two glasses), [Glisse](https://github.com/0kzh/glisse) (the bend at the rim), glimm by Noman Ijaz (the lean of the page, the band of Sweep), Distortion Waves by Jakub Antalik (the wave of Sweep), Arc UI (the look of Carousel and Date Reel), Chánh Đại's Apple Carousel and Apple Accordion, HorizonX's Glass Edge Slider (the bend at the ends of Carousel), the spinning counter of Transitions.dev, Hugeicons (play and pause), and UI SDK (behaviour, placement, sums).

## Licence

MIT, as the original. See [LICENSE](LICENSE); the frosted material carries the notices quoted in `src/surface.rs`.

Part of the behaviour comes from `@ui-sdk/core` 0.1.0-beta.13 ([vercel-labs/ui](https://github.com/vercel-labs/ui), Copyright 2026 Vercel, Inc.), which is under the Apache License 2.0: see [LICENSE-APACHE](LICENSE-APACHE). These files come from it and were changed: its TypeScript was rewritten in Rust, and what the components here do not need was left out.

* `src/components/carousel/rail.rs`: how the carousel is dragged, flung and snaps
* `src/components/toast.rs`: the queue, the timers, the measures of the stack and the swipe
* `src/components/date_reel.rs`: the value of the date and time input
* `src/place.rs`: where an open surface is placed
* `src/steps.rs`: the steps of a slider's value
* `src/text.rs`: finding an item by what is typed

The menus, Select, Popover and Search (`src/popup.rs` and `menu.rs`, `opener.rs`, `popover.rs`, `rows.rs`, `search.rs`, `select.rs` in `src/components/`) also follow it in what the pointer and the keys do.
