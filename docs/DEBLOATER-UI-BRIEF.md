# Debloater UI research (Dec 10 2026)

## Layouts
- **UAD-ng (Iced):** top bar (refresh, reboot, device pick-list, Apps/About/Settings), one
  control row: select-all checkbox + search filling width + four narrow pick-lists in fixed
  order User (85px), Removal (150px), State (120px), List (96px). Package list (6/10 height),
  framed description panel (2/10), action row: "Export current selection (n)" left,
  "Review selection (n)" right. Distinct loading states per step with fallback actions.
  Selected package always shown in description panel; no empty detail pane. Multi-user is
  a pick-list; protected user gets an explanatory panel, not an empty list.
- **ADB AppControl (Windows):** tabbed (Applications/Tools/Console/Settings/About). Real
  table: checkbox, app icon + friendly name, package ID, size; state filter chips above;
  right-hand action rail. Killer feature: Debloat Wizard — preset levels for beginners vs
  advanced, saved presets re-apply a whole set to a new phone in one click.
- **Canta (Android, Shizuku):** one scrolling list, Material 3, bottom tabs (All/Uninstalled),
  floating red trash button only when something is selected, filter top-right, search top.
  Tap row -> detail with description -> Delete -> OK. Uninstalled tab is the restore path.
- **App Manager (Android):** opposite extreme — as much info as possible on the main page.
  Powerful, feels expert-only. Warning against density.

## Row / detail
- UAD-ng row: checkbox + package id only + one 100px verb button. No icon, description,
  badge. Detail = description text only in a framed editor below. No name header, chips.
- ADB AppControl row: icon + friendly name (not raw id), package id, size, checkbox.
- Canta row: app icon + friendly name + safety badge; checkbox in multi-select.
- Pattern: row = identity + one glanceable safety signal + one action; detail = the story
  (what it does, what breaks, dependencies, size, restore path).

## Colour / badges
- UAD-ng theme: no per-tier row colour. Single accent per theme; danger/ok text only in
  review modal; Unsafe enforced by disabling checkbox/action (greyed), not a badge.
- Canta (clearest): green Recommended, yellow/amber Advanced/Expert, pink/red Unsafe.
  Always coloured badge PLUS the word — never colour alone.
- Trust comes from: visible safety verdict on every row, plain-language consequences before
  acting, obvious undo, counts everywhere, one primary action per screen, disabled until
  it means something. Clutter comes from: raw ids as only label, four filter dropdowns
  with no labels/counts, every row carrying its own red Uninstall button (wall of red),
  settings buried behind a tab.

## Ideas to steal, ranked
1. Safety badge on every row, icon + word + colour (Canta). Green ✓ Recommended / amber !
   Advanced / orange ⚠ Expert / red ✕ Unsafe, small pill at row's right edge.
2. "Safe to remove" headline strip: "312 Recommended safe · 48 Advanced · 12 Unsafe —
   0 selected", counts as clickable filters.
3. One horizontal control row (UAD-ng control_panel, labelled). Select-all + search (fill)
   + User + Safety + State + List, fixed order; device as a header card (model, Android
   version, serial, user), not a ComboBox in the filter stack.
4. UAD-ng's review modal, kept — with recap table: per-tier rows "Recommended — Uninstall
   12 / Restore 0" with red/green counts, selected-package list with tier + list + name +
   action, user radio buttons, plain-language warning about cross-user effects.
5. Friendly name + app icon in the row. Package id is secondary line in Caption grey;
   primary line is a human name (from description's first line, or id's last segment
   prettified). Add size when ADB can report it.
6. Canta's Uninstalled tab as restore home — persistent second view listing everything
   removed, one-tap Restore per row, instead of only "Restore all from last batch".
7. ADB AppControl presets — save/load named selections, one-click "Select all Recommended"
   (Unsafe excluded by construction).
8. State, not modals, for device problems. No-device / unauthorised / ADB-missing each get
   a full empty-state panel with exact next step + button — never a blank list.
