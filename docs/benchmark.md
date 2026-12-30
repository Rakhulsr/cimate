# Benchmark

[Commands](#commands) | [The background process](#the-background-process) | [What the wallpaper costs in Kitty](#what-the-wallpaper-costs-in-kitty) | [Moving wallpapers](#moving-wallpapers) | [Does Kitty stay as fast](#does-kitty-stay-as-fast)

## Commands

Release binary for x86_64 on an AMD Ryzen 7 7435HS, wallpaper size 1920x1080. Time is the median of 10 runs, memory is the highest resident size. The call to Kitty is replaced by an empty program, and no background process is started.

| Command | Time | Peak memory |
|:--|--:|--:|
| `cimate config` | 0.5 ms | 0.9 MB |
| `cimate init` | 0.6 ms | 0.9 MB |
| `cimate convert`, JPEG 1920x1080 | 91 ms | 10 MB |
| `cimate convert`, JPEG 2688x1512 | 131 ms | 17 MB |
| `cimate convert`, JPEG 3840x2160 | 149 ms | 28 MB |
| `cimate convert`, JPEG 6000x4000 | 287 ms | 74 MB |
| `cimate convert`, progressive JPEG 6000x4000 | 400 ms | 148 MB |

The memory is mostly the decoded image itself, which is held once and given back when the command ends.

### Several Kitties

A still image is sent to every open Kitty before the command returns. JPEG 2688x1512, median of 8 runs, with programs that only receive the image in place of the other Kitties:

| Open Kitties | Time | Peak memory |
|:--|--:|--:|
| 1 | 158 ms | 20.5 MB |
| 4 | 190 ms | 20.5 MB |
| 16 | 330 ms | 20.5 MB |
| 4, one of them frozen | 1187 ms | 20.6 MB |

Commands given at the same time run one after another, so only one of them holds an image.

## The background process

After a still image one process stays and waits until `config.toml` is saved. JPEG 1920x1080, with a program that only receives the image in place of Kitty:

| | |
|:--|--:|
| Added to the time of `cimate convert` | 11 ms |
| Processor time while it sleeps, over 10 seconds | 0 |
| Resident memory before the first save | 4.7 MB |
| Resident memory after a save | 12 MB |
| From saving another `theme` until the new wallpaper is sent | 0.27 s |

The process of a moving wallpaper takes 5.4 MB and 0.5% of a core with one Kitty, 5.6 MB and 1.2% with 4, and 5.5 MB and 2.5% with 16. This is resident memory while the stored frames are replayed.

## What the wallpaper costs in Kitty

Kitty keeps the wallpaper loaded. Proportional memory (PSS) of Kitty 0.51.1 with one window, without memory on the graphics card:

| Wallpaper | Kitty | Added |
|:--|--:|--:|
| none | 62 MB | |
| 960x540 | 70 MB | 8 MB |
| 1920x1080 | 77 MB | 15 MB |
| 3840x2160 | 85 MB | 23 MB |

## Moving wallpapers

A 640x480 H.264 video of 4 seconds, shown at 1280x720 and `brightness` 15 in Kitty 0.51.1 with one window. One run of 10 seconds each. Processor time is a share of one core, memory is PSS without memory on the graphics card.

| Wallpaper | Kitty | `cimate` | Memory of Kitty | Memory of `cimate` |
|:--|--:|--:|--:|--:|
| none | 0.3% | | 125 MB | |
| still image | 0.2% | | 141 MB | |
| video, `fps` 5 | 6.3% | 0.4% | 155 MB | 10 MB |
| video, `fps` 10 | 11.5% | 0.8% | 155 MB | 9 MB |
| video, `fps` 15 | 17.9% | 1.1% | 155 MB | 8 MB |

Every separately started Kitty draws the frames itself, so each costs what is shown for Kitty here. Windows and tabs of one Kitty share that. After the last Kitty is closed, `cimate` does not run.

During the first round, while the frames are drawn and stored, `cimate` itself takes about 36% at 10 frames per second, and `ffmpeg` runs beside it. A video too long to be stored stays at that kind of cost.

The stored frames of this video take 5.6 MB on disk. They are read one at a time, so memory does not depend on the length of the video.

## Does Kitty stay as fast

Kitty 0.51.1 on Wayland with an NVIDIA RTX 4050, started separately for each measurement with the wallpaper size 1920x1080. The video is 640x480 and 4 seconds long.

Opening is the time until a program in the new window gets its first answer from Kitty, closing the time from the end of that program to the end of Kitty. Median of 8 windows:

| Wallpaper | Opening | Closing |
|:--|--:|--:|
| none | 246 ms | 67 ms |
| still image | 244 ms | 72 ms |
| video, `fps` 10 | 248 ms | 67 ms |
| video, `fps` 30 | 255 ms | 67 ms |

The differences are within the variation between runs.

In an open window a program wrote text and asked for the cursor position for 6 seconds, about 1600 to 1900 times. Throughput is from `kitten __benchmark__`, one run each. The processor time of Kitty includes answering these questions.

| Wallpaper | Median answer | Slowest 1% from | Slowest | ASCII text | Kitty |
|:--|--:|--:|--:|--:|--:|
| none | 0.08 ms | 2.9 ms | 4.1 ms | 137 MB/s | 11% |
| still image | 0.09 ms | 0.4 ms | 4.1 ms | 146 MB/s | 11% |
| video, `fps` 10 | 0.09 ms | 8.7 ms | 11.1 ms | 137 MB/s | 20% |
| video, `fps` 30 | 0.09 ms | 8.8 ms | 10.9 ms | 125 MB/s | 27% |

Every answer was correct, with wide characters, colors, tabs and the alternate screen. A video delays some answers by up to 11 ms, less than one frame of a 60 Hz screen. A lower `fps` makes that rarer.

Not measured: real key presses, the time until the first frame is visible, the load of the graphics card, and battery use.
