# Home/dashboard UX for a desktop debloater (Dec 10 2026)

## Reference apps
- **Windows 11 Settings Home:** not a list of settings. Device identity block on top,
  live status on the right, up to seven interactive cards below (Recommended settings,
  Cloud storage, Personalization, Bluetooth…) — overview + quick access + manage.
  Structure: identity -> live status -> clickable summary cards.
- **PowerToys dashboard:** rebuilt twice for the same reason — old module list was hard to
  scan. Card dashboard separating quick launching, shortcuts, utility toggles, "so they're
  more glanceable… you can see what's on, what's off, and what shortcuts you've got."
- **Files Home:** widget dashboard (Quick access, Drives, Network, Tags, Recent files),
  toggleable widgets; home answers "where do I go next?", browsing is one click away.
- **UAD-ng / ADB AppControl (counter-examples):** no home page — straight into top bar +
  control row + full package list. Efficient for experts, bewildering first time: hundreds
  of cryptic ids, no answer to "is my phone OK, and what should I do first?"

## Dashboard guidance (NN/g)
Dashboard = "a collection of data visualizations on a single page that gives at-a-glance
information people can act on quickly." Layers: (1) Title + at most one primary action,
(2) Metrics — few numbers answering the main question, value larger than label,
(3) Records — the table/list behind the numbers, (4) Interpretation — what changed and why,
from real data only. Main status first in scan path, action next to the number that
justifies it. Keep previous numbers on screen while new data loads, dimmed, with a
last-updated time — never let stale numbers read as current.
Progressive disclosure: show the few most important options first, rest on request;
level 1 must let a first-time user finish the top task; split by frequency; door to level 2
clearly labelled; keep to two levels; never hide decision-critical info (risks, restore path).

## Stat cards
3-5 headline metrics, each clickable to the records behind it. One big number (Title 28),
short label, small icon, status colour sparingly. Five-to-nine elements per view max; one
metric leads. For this app, in order: Safe to remove (green ✓, Recommended count) ->
Packages Safety=Recommended; Disabled (count) -> State=Disabled; Uninstalled (count) ->
State=Uninstalled (restore home); Needs care (red ✕, Unsafe count) -> Safety=Unsafe.
Total packages belongs in the device hero, not the row. Show real count or explicit "—"
when unknown; a card reading 0 before any scan is a lie — dim + "not scanned yet."

## Quick actions
2-3 most-used actions live on home as verb-labelled buttons; rest one labelled click away.
Debloater top actions: Scan / Refresh device (the one Accent primary), Select all
Recommended (one-click safe debloat), Restore all (only when something was removed —
the trust anchor), Browse all packages (door to level 2, labelled with count).
NOT on home: filter ComboBoxes, per-package actions, export/import, expert toggles.

## Structure: list stops being the home page
Home (level 1): device hero, 4 stat cards, quick actions, getting-started checklist
(first run only), recent activity, list freshness. No package list, no filters.
Packages (level 2): existing list/details page, reached from a stat card (filter
pre-applied) or nav. Two levels, one clear door each way.

## Empty state: no device as a getting-started checklist
Bare "No device connected" + Refresh is a dead end. Checklist of setup tasks:
(1) Enable Developer options, (2) Turn on USB debugging, (3) Connect phone by USB,
(4) Authorise this PC. Steps the app can verify get a ✓ as they happen; next incomplete
step gets the primary button. Stat cards dimmed with "—" + "Scan a device to see counts".
Quick actions collapse to one: Refresh devices. List freshness card still shows
("Debloat list: UAD-ng 1.3.1, 5,399 entries, embedded — works offline").

## Feeling alive
Recency ("Last scanned 12 min ago"), recent activity (last 5 log lines on Home, not buried
on a separate page), list freshness ("List updated 10 Dec 2026 · embedded snapshot").
A home page with no timestamps reads as a screenshot; with them, as a tool that knows
the state of the world.

## Audit of v2 home (app.rs packages_view / device_card / detail_view)
- First screen: "Packages" 28px + "0 of 0 shown • 0 selected" (a list name, not a
  situation; all-zero counts); device card ("No device connected", grey detail, tier
  counts as one plain-text sentence, ComboBox with single empty entry, Refresh);
  five controls in a row; centred empty state repeating "No device connected" with the
  same steps and same Refresh — same message twice, 200px apart; status caption at the
  very top — a third copy in 12px grey.
- No Home: nav is Packages / Activity Log / Settings; first screen is a workbench.
- Device card does four jobs at once (identity, tier summary, picker, refresh) — reads
  as a form, not a status. Tier counts plain text, not cards, not clickable, not coloured.
- Count line lies by omission: "0 of 0 shown" before a scan = "scanned, zero packages".
  No "not scanned yet", no last-scan time.
- Detail pane (380px) always reserved even when nothing is selected.
- Filters precede content: five controls above an empty list.
- Recent activity exiled to its own page; log view itself is one unstyled card of plain
  text, no timestamps, no icons, no outcome colour.
- Detail view: right content, weak hierarchy — dependencies as plain Body text,
  consequence as Body Strong with no icon, no size / last-changed info.
- No quick actions on first open except Refresh and Select-all-Recommended (buried in
  the filter row). Restore all only a small status-bar button after a batch.

## Home redesign proposal (1280x800, Reactor-feasible)
Nav: Home / Packages / Activity Log / Settings, Home default. Home = ScrollViewer of cards,
24px margin, 16px gaps:
1. Header row: "Home" Title 28 left; right one Accent button — "Refresh devices" / "Scan
   again" — plus caption: "Last scanned 12 min ago · List: UAD-ng 1.3.1, 10 Dec 2026."
2. Device hero card (full width): 48px Phone icon, model Subtitle 20, detail "Android SDK
   34 · User 0 · R5C…", right-aligned status pill: green "Connected" / amber "Unauthorised"
   / grey "No device". Device picker only when 2+ devices exist. No-device variant: hero
   becomes getting-started checklist.
3. Stat cards row (4 cards, ~200x96, 12px gaps): Safe to remove / Disabled / Uninstalled /
   Needs care; big number + label + icon; each a Button navigating to Packages with that
   filter pre-applied. Dimmed with "—" before a scan.
4. Quick actions row: "Select all Recommended" (Accent, disabled until scan with
   Recommended>0), "Restore all" (only when something removed), "Browse all packages →"
   (Subtle, shows count).
5. Two-column row (2fr/1fr, 16px gap): left Recent activity card (last 5 log lines with
   time + outcome icon, "View full log →" footer); right About this list card (list
   version, entry count, embedded-vs-refreshed state, "Check for list update", safety
   sentence).
6. Packages page unchanged in substance: device card slimmed to identity + picker only
   (tier counts move to Home); toolbar, list, detail, batch bar kept. Stat-card clicks
   land here with the filter already set.
Sizes: stat cards ~200x96 (number 28, label 12), hero ~96px tall, quick-action buttons
32px, activity rows 40px. New state needed: last_scan timestamp, per-stat-card navigation
messages, checklist step state derived from ADB reports.
