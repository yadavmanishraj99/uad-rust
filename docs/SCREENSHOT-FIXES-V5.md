# Screenshot audit — v4 Home + Packages (Dec 10 2026)

Manishraj sent two screenshots (emulator google sdk_gphone64_x86_64, 265 packages,
Android SDK 37, dark theme, pink system accent). This is the first time the app was
actually SEEN. Defects, in order of damage:

## 1. Stat cards all render in one cell — the garbled mess (CRITICAL)
All four stat cards overlap in the first grid column: "✓38" with the four icons
and four labels ("Safe to remove / Disabled / Uninstalled / Needs care") printed
on top of each other in one grey card. Root cause: in home_view the stat Grid's
children are the four stat-card Views with NO .grid_column() set — a View defaults
to column 0. v3 had the same bug; v4 kept it. Fix: stat_card sets
.grid_column(index) on its Border.

## 2. Text does not wrap anywhere — clipped mid-word (CRITICAL)
Detail pane: "Apk file name: framewo" cut off. About-this-list card: "5399 entries ·
emb" and "a fa" cut off. Root cause: body_text() never sets text_wrapping, and
TextBlock defaults to NoWrap. Fix: .text_wrapping(TextWrapping::Wrap) in body_text()
(which covers detail descriptions, About card, recent activity, checklist).

## 3. Home title overlaps the status line
"Home" is printed over "265 package(s) on google sdk_gphone64_x86_64." Root cause:
in v4 home_view the content Grid is wrapped in a ScrollViewer that has NO
.grid_row(1) — the ScrollViewer defaults to row 0 of the content Grid, on top of
the status bar. Fix: .grid_row(1) on both home ScrollViewers, and drop the status
caption from status_bar entirely (it duplicates the device card + count line;
only the error InfoBar, loading ProgressBar and Restore-all button stay).

## 4. Row right side stacks and clips
Badge pill stretches to the full 150px column, then state + Disable button wrap
to a second line, and the first row's Disable button is half-clipped by the next
row. Fix: right column becomes ONE horizontal line — pill (sized to content) +
state caption + action button, vertically centred; column width Auto instead of
150px fixed.

## 5. Everything else that is actually fine (do not "fix")
- Mica works: title bar / nav pane are tinted dark maroon by the wallpaper.
- Pink "Select all Recommended" is the user's Windows accent colour — correct.
- Monogram icons, name + id rows, device card, nav icons, detail pills all render.
- Safety bar segments render at correct proportions.
- "Restore all" correctly greyed out (nothing removed yet).
- Recent activity shows two identical scan lines — the app scanned twice
  (auto-refresh on launch + a refresh); not a layout defect.

## What v5 changes
stat_card .grid_column(index); ScrollViewer .grid_row(1) on Home; status caption
removed from status_bar; body_text wraps; row right side is one horizontal line
with an Auto column. No new features, no new screens — this is a defect-fix
release driven by the screenshots.
