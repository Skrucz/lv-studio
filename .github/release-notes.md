## LV Studio 0.4.2

- The editor follows the system theme and falls back to light when no preference is available. Existing light and dark choices are kept; use **View** to switch back to the system theme.
- The Linux AppImage now includes AppImageUpdate metadata and a matching `.zsync` download for future updates. If you are on 0.4.1 or older, download this release manually once.
- Linux packages still target glibc 2.35 or newer. The AppImage build checks that the bundled files do not raise that minimum.
