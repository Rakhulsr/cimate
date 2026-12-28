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
