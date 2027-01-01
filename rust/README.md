# Liquid Glass in Rust

A port of [liquid-glass](https://github.com/bilalgursen/liquid-glass) by Bilal Abdullah Gürşen (MIT) to Rust and wgpu. It follows the original TypeScript and GLSL line by line and keeps every number as it is.

原项目 [liquid-glass](https://github.com/bilalgursen/liquid-glass)（作者 Bilal Abdullah Gürşen，MIT）的 Rust 复刻版：逐行移植，数值一个不改，用 wgpu 绘制。

## How it is checked

The same input at the same times goes to the original website and to this crate. Two things are compared on every frame: the parameters given to the shader, and the pixels.

Text is not part of the port: a label is a picture its caller draws, so how its letters look is up to the caller's text renderer.

## Components

In progress. `ported` means the code is here; the numbers of the comparison are added once a component has been measured.

| Component | State |
| --- | --- |
| Button | in progress |
| Action Button | in progress |
| Tabs | in progress |
| Tab Bar | in progress |
| Badge | in progress |
| Slide to Confirm | in progress |
| Card | in progress |
| Slider | in progress |
| Switch | in progress |
| Checkbox | in progress |
| Select | in progress |
| Button Group | in progress |
| Dropdown Menu | in progress |
| Popover | in progress |
| Menu | in progress |
| Search | in progress |
| Input | in progress |
| Dialog | in progress |
| Accordion | in progress |
| Toast | in progress |
| Date Reel | in progress |
| Carousel | in progress |
| Sweep | in progress |

## Licence

MIT, as the original. See [LICENSE](LICENSE); the frosted material carries the notices quoted in `src/surface.rs`.
