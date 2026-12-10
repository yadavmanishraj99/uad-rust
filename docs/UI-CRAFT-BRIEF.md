# Visual-craft brief — polished WinUI 3 / Fluent 2 (Dec 10 2026)

Why v1 reads as "worst UI": functionally assembled from stock controls but visually
uncomposed — vertical filter stack, plain Grid rows, unstyled detail StackPanel, no icons,
no cards, no page title, no hierarchy. Polished WinUI is the same controls with the right
tokens, spacing, and one clear surface hierarchy.

## Tokens
- Type ramp (Segoe UI Variable only): Caption 12/16, Body 14/20, Body Strong 14/20 semibold
  (600), Body Large 18/24, Subtitle 20/28 semibold, Title 28/36 semibold, Title Large 40/52.
  Sentence case; semibold never bold for emphasis; never ALL-CAPS titles.
- Spacing, 4px grid: 8px between buttons, 8px control-to-header, 12px control-to-label and
  between content areas, 16px surface-to-edge text, 24px title-to-content, 32px above group
  header, 24-36px page side margins. One margin on every page.
- Radii: 4px controls, 8px cards/flyouts/dialogs, 2px under 32px, pill (50%) badges/avatars.
- Brushes, never hardcoded hex: CardBackgroundFillColorDefault + 1px CardStrokeColorDefault
  for cards, LayerFillColorDefault for content layer over Mica, TextFillColorPrimary /
  Secondary, SystemAccentColor only for selection and the single primary action.
  Contrast >=4.5:1, check Light/Dark/High Contrast.
- Materials: Mica (or Mica Alt for tabbed title bar) on the WINDOW ONLY. Acrylic only for
  transient surfaces. Never opaque Background on Window/NavigationView/page Grid — paints
  over Mica, the single most common reason a WinUI app looks flat and grey. Depth comes
  from strokes, not drop shadows.

## Shell
- Window 1280x800, min ~1024x640. TitleBar 48px when it holds search: icon + name,
  subtitle = selected device, search in the middle (max ~360px).
- NavigationView Left, PaneDisplayMode Auto, open pane 220-320px, Settings at bottom,
  max 5-7 items, each icon + label.
- Page anatomy: page title (Title 28) -> CommandBar at right of title row (primary visible,
  rest in overflow) -> one persistent InfoBar strip -> content on cards. One accent button
  per page, verb-labelled, never two competing primaries.
- Breakpoints: <=640 stacked, 641-1007 compact nav, >=1008 expanded nav / multi-pane.

## List/details
- List pane 320-420px, detail card 320-400px, 12-16px apart. Pre-select first filtered item.
- Row 56-64px, one Grid, two lines: 32px icon left, line 1 name Body Strong 14 truncated,
  line 2 package ID Caption 12 secondary. Right: state + safety badge. Row click = select;
  checkbox = batch — distinct. Selected = accent-tinted fill with left accent edge, visibly
  different from hover.
- Badges — pill chips, never bare text: 16-20px tall, 4-8px horizontal padding, icon + word.
  Green Success, amber Caution, orange Attention, red Critical. Do NOT use InfoBadge for
  this (it is a count dot, not a status label).
- Detail pane = card, 16px padding, 8px radius, 1px card stroke: name Subtitle 20 semibold +
  ID Caption secondary with Copy icon-button; two chips (list, state); safety chip +
  one-line consequence; description Body 14; Dependencies/Needed-by as wrapped chips; ONE
  verb-labelled primary action, secondaries as a quiet row beneath.
- Density: 32px controls, 56-64px two-line rows, touch targets >=40x40.

## Filter/search
- Search in TitleBar, debounced 150-300ms. Filters = ONE horizontal toolbar row under title:
  ComboBoxes with headers (Device/List/State/Safety), fixed order, 8px apart, 32px tall,
  plus live count line Caption secondary. Filters only once a device is loaded.
- Selection feedback: batch bar appears (card at bottom of list / CommandBar row) with
  verb-labelled primary action + count.

## Empty/loading/error
Every surface handles loading, empty, error, offline/permission, selection.
- Loading: determinate ProgressBar with text for work with progress; indeterminate
  ProgressRing + a sentence for initial scan — never a bare spinner.
- Empty: centred composition — 48-64px FontIcon secondary, Subtitle, one Body sentence,
  ONE primary button. No results: "No packages match '<query>'" + Clear filters.
- Error: persistent Error InfoBar with action, not a repeated dialog; failed pm = row/log entry.
- Destructive: ContentDialog only for batch; title is the instruction, body names
  device/user + consequence, Unsafe/Expert listed separately, primary verb-labelled left,
  Cancel right and default. After batch: Success InfoBar with real "Restore all".

## Icons
- SymbolIcon when glyph is in Symbol enum; FontIcon with ThemeResource SymbolThemeFontFamily
  (Segoe Fluent Icons) for everything else — never hard-code the font family. PathIcon only
  for custom vector. Avoid BitmapIcon.
- Sizes: 16 inline, 20 default, 24 emphasis, 32 list icons, 48-64 empty-state art. Filled
  glyphs for selected/emphasis. Every icon gets a label or AutomationProperties.Name.
  No emoji, no coloured icon soup: one accent colour, neutrals elsewhere.

## Beginner mistakes
Opaque backgrounds over Mica; Acrylic as whole-window background; vertical filter stacks;
Button as a list row; hardcoded hex; bold/ALL-CAPS; text-only badges, colour-only status,
no icons; no page title/CommandBar/empty state; ListView in StackPanel/Auto row; modal for
non-blocking hint; two primary buttons, "OK"/"Yes"; touch targets <40px; focus ring
suppressed; designing at one window size only.
