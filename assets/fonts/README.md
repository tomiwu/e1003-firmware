# Fonts

Licence: SIL Open Font License 1.1. See `OFL-DMSans.txt` and `OFL-IBMPlexSerif.txt`.

| File | Source |
|---|---|
| `IBMPlexSerif-Bold.ttf` | IBM Plex Serif Bold 700, Google Fonts (`ofl/ibmplexserif`), not changed. |
| `DMSans-Regular.ttf` | DM Sans, static instance `wght=400 opsz=14` of the Google Fonts variable font. |
| `DMSans-SemiBold.ttf` | DM Sans, static instance `wght=600 opsz=14`. |
| `DMSans-Bold.ttf` | DM Sans, static instance `wght=700 opsz=14`. |

The DM Sans instances were made with fontTools 4.65.0:
`fonttools varLib.instancer DMSans-VariableFont_opsz,wght.ttf wght=600 opsz=14 --static --update-name-table`.

`cargo run -p xtask -- fonts` rasterises these files to the atlas in `crates/e1003-core/src/text/`.
