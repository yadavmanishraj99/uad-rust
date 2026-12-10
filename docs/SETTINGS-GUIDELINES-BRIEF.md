# Windows Settings app design — pattern guide (Dec 10 2026)

Sources: Microsoft Learn "Guidelines for app settings"; Windows Community Toolkit
SettingsCard / SettingsExpander docs; Windows 11 Settings app behaviour.

## Structure
- Two-pane: left nav categories with icons; page on the right; pane stays visible.
- Home first: overview with account info + interactive cards, frequent tasks one click away.
- Search at top ("Find a setting", Ctrl+E), matches keywords, jumps to the option.
- Settings is the LAST nav item, pinned to bottom (NavigationView built-in settings item).
- Page: full-screen, one scrollable column, max width ~1000-1100px. Title (28) at top,
  sections top-to-bottom. No side-by-side columns of settings.

## SettingsCard — the atom
Slots: HeaderIcon (20px Fluent icon, neutral) | Header (1-2 words, Body 14 semibold) |
Description under header (Caption 12, secondary — what it does, and why if disabled) |
Content right-aligned (ToggleSwitch / ComboBox / Button / TextBox) |
ActionIcon chevron far right only when whole card is clickable.
Geometry: ~68-70px min height (52 compact), 4px corner radius, 1px card-stroke,
16px internal padding, 3-4px gap between cards in a group. Section headers Body Strong 14,
30px above, 6px below. Page margins 24px (36px bottom). Below ~640px content moves under
header; below ~286px icon hides.
SettingsExpander: SettingsCard with collapsible body; header row carries its own primary
control, expanding reveals more SettingsCards. Never nest deeper than one level.
Use: binary on/off -> Card + ToggleSwitch; 2-5 sub-options -> Expander or RadioButtons;
4+ compact choices -> Card + ComboBox; navigation/destination -> clickable card + chevron;
pure info (version, licences) -> About expander at bottom, never mid-page.

## Grouping
One section header per group, Body Strong 14. Four or five settings per section, four or
five sections per page; combine less-used into an expander. Order by frequency of use,
not alphabetically; About always last. Cards in a group 3-4px apart. If a setting is
irrelevant, DISABLE the card and explain why in Description — do not hide it.
No Save/Apply button: changing a setting applies immediately; if it needs a restart or
re-scan, say so in Description, never with a confirmation dialog.

## Controls
- ToggleSwitch: binary on/off, default for almost everything. Label names the setting,
  never the state. Never a toggle for an action or for a choice between two things;
  use CheckBox when the change only applies on Submit/Next.
- ComboBox: one choice from 4+ options (theme, default action, list source). 2-5 mutually
  exclusive options where seeing all matters -> RadioButtons.
- TextBox (+ Browse): paths/free text only, input matched to content. Path = read-only
  TextBox + "Browse" button, never a bare editable path.
- Button: immediate action (Refresh, Check for updates, Export, Reset, Clear), verb-labelled,
  one per card, on the right. Destructive actions get a confirming ContentDialog.
- HyperlinkButton: in-page navigation / external links (repo, bug report, policy).
- NOT settings: normal workflow (device selection, scanning, uninstalling) — those live
  on the main page; anything changed every session.

## Search-in-settings
One search box at top of page (or TitleBar, Ctrl+E/F). Keyword match against card header +
description + section name. Filtering hides non-matching cards and empty section headers;
"No settings match '<query>'" empty state with Clear button — never a blank page.
Search is a jump: Enter opens first match.

## What a utility app's settings include (in frequency order)
- Appearance: Theme ComboBox (Use system setting / Light / Dark — Microsoft's exact wording).
- Device & ADB: ADB path (TextBox + Browse, default `adb` on PATH, "Test" runs `adb version`).
  Connection ComboBox. Auto-refresh devices ToggleSwitch.
- Debloat behaviour: Default action ComboBox (Disable recommended / Uninstall). Ask before
  batch ToggleSwitch. Include uninstalled packages ToggleSwitch. Show Unsafe packages
  ToggleSwitch. Multi-user mode ComboBox.
- Safety: Expert mode ToggleSwitch. Snapshot before every batch ToggleSwitch (on by default).
  Confirm single actions ToggleSwitch.
- Backups & lists: Backup folder (TextBox + Browse). Keep snapshots ComboBox (7/30/90 days).
  Debloat list source ComboBox + Check now Button.
- About (SettingsExpander, last): icon + name + version collapsed; expanded: repo link,
  "Report a bug", dependencies (UAD-ng lists, windows-reactor, Windows App SDK), copyright,
  "Reset all settings" destructive Button.

## Accessibility / keyboard / theme
Every card's control Tab-reachable in reading order; Space toggles; Enter activates;
Esc closes expander/dialog; Ctrl+E/F focuses search. Icon-only controls get
AutomationProperties.Name. Contrast >=4.5:1, targets >=40x40, focus ring never suppressed.
Theme brushes only; theme changes apply immediately, no restart. Layout survives 200%
text scaling without clipping.

## Reactor caveat
No SettingsCard/SettingsExpander in windows-reactor (Community Toolkit is XAML-only).
Hand-build: Border (CardBackground, CardStroke, radius 4, padding 16) + Grid (icon column,
header+description StackPanel, right-aligned control) + Reactor Expander for collapsible groups.
