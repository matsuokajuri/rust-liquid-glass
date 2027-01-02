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

Needs Rust 1.92 and a GPU that wgpu 30 draws with (Direct3D 12, Vulkan or Metal). It has been run on Windows only, with Vulkan and with Direct3D 12.

## How it is checked

The same input at the same times goes to the original website and to this crate. Both stand still between frames, so that each frame can be compared:

* the parameters given to the shader: off when they differ by more than 0.0002;
* the places, sizes, colours and opacities of what stands around the glass: off when they differ by more than a browser rounds;
* the pixels, at two device pixels per CSS pixel, in both themes: how far apart they are on average, and at most, of 255; and how many of them are more than 4 apart.

Text is not part of the port: a label is a picture its caller draws, so how its letters look is up to the caller's text renderer. Labels are left out on both sides when pixels are compared.

The recordings are not in this repository. The programs that compare them are, in `examples/compare_*.rs`.

## Components

Measured with Vulkan, all of them with the same version of the code. A draw is off when any parameter of the shader is. "Most" is the largest difference of a single pixel in all pictures; the last column is the share of the pixels around the glass, in both themes together. The larger differences are explained below the table. 22 pictures are left out: in 10 the browser's screenshot is broken, in 12 the original had no glass yet.

| Component | Parameters and styles | Pixels, dark: mean (most) | Pixels, light: mean (most) | More than 4 apart |
| --- | --- | --- | --- | --- |
| Glass layer | 25,819 draws, 0 off; 69,304 styles, 0 off | 0.048 (67) | 0.041 (66) | 0.35 % |
| Button | 20,532 draws, 0 off; 337,622 styles, 0 off | 0.086 (59) | 0.052 (37) | 0.53 % |
| Action Button | 7,514 draws, 0 off; 116,158 styles, 0 off | 0.001 (45) | 0.002 (45) | 0.00 % |
| Button Group | 11,752 draws, 0 off; 310,328 styles, 0 off | 0.001 (8) | 0.001 (10) | 0.00 % |
| Counter | 48,216 styles, 0 off | 0.079 (122) | 0.085 (124) | 0.41 % |
| Tabs | 15,843 draws, 0 off; 2,965,720 styles, 96 off | 0.065 (234) | 0.052 (232) | 0.04 % |
| Tab Bar | 18,467 draws, 0 off; 219,494 styles, 0 off | 0.024 (255) | 0.024 (232) | 0.14 % |
| Badge | 6,996 draws, 0 off; 6,996 styles, 0 off | 0.143 (67) | 0.105 (60) | 1.01 % |
| Switch | 7,562 draws, 0 off; styles: 0 off | 0.005 (3) | 0.005 (3) | 0.00 % |
| Checkbox | 9,060 draws, 0 off; styles: 0 off | 0.006 (5) | 0.009 (5) | 0.00 % |
| Range Slider | 8,472 draws, 0 off; styles: 0 off | 0.001 (8) | 0.001 (10) | 0.00 % |
| Slide to Confirm | 37,809 draws, 0 off; styles: 0 off | 0.009 (53) | 0.004 (72) | 0.00 % |
| Menu | 9,116 draws, 0 off; 640,142 styles, 4 off | 0.042 (115) | 0.049 (99) | 0.04 % |
| Dropdown Menu | 13,470 draws, 0 off; 884,616 styles, 0 off | 0.034 (107) | 0.041 (46) | 0.00 % |
| Popover | 5,018 draws, 0 off; 648,328 styles, 369 off | 0.033 (52) | 0.060 (50) | 0.06 % |
| Select | 12,096 draws, 30 off; 480,240 styles, 84 off | 0.032 (77) | 0.034 (52) | 0.05 % |
| Search | 2,467 draws, 0 off; 345,869 styles, 3 off | 0.026 (9) | 0.026 (15) | 0.00 % |
| Card | 2,111 draws, 0 off; 72,512 styles, 0 off | 0.007 (104) | 0.018 (104) | 0.00 % |
| Dialog | 774 draws, 0 off; 274,942 styles, 205 off | 0.025 (52) | 0.077 (63) | 0.02 % |
| Input | 6,046 draws, 0 off; 388,606 styles, 0 off | 0.016 (54) | 0.013 (55) | 0.03 % |
| Toast | 6,462 draws, 65 off; 697,358 styles, 240 off | 0.030 (55) | 0.075 (65) | 0.00 % |
| Accordion | 26,215 draws, 0 off; 611,119 styles, 0 off | 0.001 (27) | 0.004 (121) | 0.02 % |
| Date Reel | 10,547,258 styles, 0 off | 0.084 (41) | 0.048 (39) | 0.17 % |
| Sweep | 83,338 draws, 0 off; 7,017,778 styles, 0 off | 0.001 (24) | 0.001 (26) | 0.00 % |
| Carousel | 57,166 draws, 0 off; 3,819,191 styles, 14 off | 0.011 (124) | 0.014 (232) | 0.04 % |

The Glass layer and the Button include scenes in which glass lies over lines of text. Without them the means are 0.007 at most and no pixel is more than 6 apart. In two recordings of the Button the caller's icons were hidden; their styles are not counted.

The Counter and the Date Reel have no glass, so there are no draws to compare. Sweep is compared over the whole page, the others around the glass.

With Direct3D 12 one recording of each component was compared. No draw was off there, and the means are within 0.003 of Vulkan's.

## What is not the same

Left as it is:

* Letters: see above. The same goes for words and icons that glass mirrors or bends. The original writes them again at the size it needs, here their picture is made smaller. This is most of what is off in the glass layer and the Button (up to 67), the Tabs, the Tab Bar (up to 255, on the outlines of its icons) and the Badge.
* A rounded box with a CSS shadow: the browser draws the shadow from a small picture it stretches, which is up to 6 of 255 off a true blur. That is not copied.
* Counter: a digit that turns is a scaled picture here, and drawn anew at every size by a browser (up to 124).
* Date Reel: thin lines along the edges of the rows that are not at their full size (up to 41). The browser squeezes a picture of the row there.
* Menu: for its first one to four frames a submenu of the original shows the plain surface that stands in for glass. Here it is glass at once.
* Select: opened by a key, it nods about 50 ms earlier than the original (30 draws, by 0.12 px at most). What is written above it is fainter in the mirror of its rim.
* Dropdown Menu, Select: single pixels of round edges that are seen through clear glass (up to 107 and 77), and beside the seam of a control and its surface (up to 50).
* Input: the colour of selected text is the caller's (up to 54).
* Carousel: a wheel turns it as in a browser without smooth scrolling.

Found, and not explained or not solved:

* Dialog: the outermost row or column of a button that is being scaled, by up to 63. The browser smooths that edge twice for some buttons and sides, and no rule was found for which.
* Toast: one parameter of 6 draws in each theme is off by 0.0003, a little past the limit.
* Carousel: single pixels of icons and rims in motion, by up to 124, and the fill of one dot for one frame.
* Single pixels on the slanted edges of icons and of a slide's outline, by up to 64. Most likely one of the four samples a pixel has lies on the other side of an edge than in the browser.
* Accordion: the focus ring of a label while it grows (up to 33).
* Popups: a crescent of about 60 pixels at the upper rim of an open Select, by up to 17.

Due to the recordings, as far as could be told:

* Popover, Dialog, Toast, Tabs: colours and fades that begin a frame earlier or later where the browser noticed a pointer at rest later than usual, or skipped a transition while its time stood still. 53 of the draws of Toast are one such case.
* Slide to Confirm, light: the 72 is in two pictures in which the browser had put the fill a fraction of a pixel aside.
* Carousel, light: the 232 is one picture of the recording that shows the new page with the old glass.
* Card: the 104 is on the edges of the stripes behind it, which the comparison draws itself.
* Toast: the 65 is a button whose fade the original skipped while it was recorded.
* Input, light: the 55 is a mirror picture that the comparison takes 0.7 s too early.
* Accordion, light: the 121 is a mirror picture that was taken before the recording began. In a second recording of that scene nothing is more than 4 apart.

Not compared: touch; real time (the recordings hold the page's clock and step it); a screen that is really scaled; other sizes than two device pixels per CSS pixel, except for the numbers of Slide to Confirm, Range Slider, Switch, Checkbox, Accordion, Date Reel and Sweep, of which a part was recorded at 1.5. At that size the browser puts some canvases of Sweep on half a pixel, and here they are on whole ones.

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
