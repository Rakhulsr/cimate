# Benchmark

Release binary for x86_64 on an AMD Ryzen 7 7435HS, wallpaper size 1920x1080. Time is the median of 10 runs, memory is the highest resident size. The call to Kitty is replaced by an empty program.

| Command | Time | Peak memory |
|:--|--:|--:|
| `cimate config` | 0.5 ms | 0.9 MB |
| `cimate init` | 0.6 ms | 0.9 MB |
| `cimate convert`, JPEG 1920x1080 | 91 ms | 10 MB |
| `cimate convert`, JPEG 2688x1512 | 131 ms | 17 MB |
| `cimate convert`, JPEG 3840x2160 | 149 ms | 28 MB |
| `cimate convert`, JPEG 6000x4000 | 287 ms | 74 MB |
| `cimate convert`, progressive JPEG 6000x4000 | 400 ms | 148 MB |

The memory is mostly the decoded image itself, which is held once. `cimate` exits after drawing and gives all of it back.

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

Every separately started Kitty draws the frames itself, so each costs what is shown for Kitty here. Windows and tabs of one Kitty share that. While no Kitty is open, `cimate` uses 0.0% and 8 MB.

During the first round, while the frames are drawn and stored, `cimate` itself takes about 36% at 10 frames per second, and `ffmpeg` runs beside it. A video too long to be stored stays at that kind of cost.

The stored frames of this video take 5.6 MB on disk. They are read one at a time, so memory does not depend on the length of the video.
