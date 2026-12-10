# windows-reactor 0.101 — polished-UI capability / limit list (Dec 10 2026)

Verified from local clone HEAD af18e40. Polish comes from composition, not restyling.

## Theme / brushes — only 8 ThemeBrush values
Accent, AccentText, PrimaryText, SolidBackground, CardBackground, CardStroke,
SystemCritical, SystemCriticalBackground. No TextFillColorSecondary, SubtleFill, LayerFill,
ControlFill. Gallery workaround: secondary text is .opacity(0.7), tertiary .opacity(0.5).
Color only argb/rgb/transparent. Use ThemeBrush for structural, Color::rgb only for
intentional accents/badges, opacity for hierarchy. Hard-coded colours break dark/high-contrast.
Escape hatch: ResourceOverrides (string keys, values Color|Thickness|CornerRadius only),
e.g. ButtonBackground/ButtonForeground/ButtonBorderThemeThickness/ControlCornerRadius.

## Backdrops / window
SystemBackdrop::{None, Mica, MicaAlt, Acrylic} (default None). WindowVisuals: .backdrop,
.theme(System/Light/Dark), .client_size, .constraints, .icon, .initial_position/placement,
.always_on_top, .minimizable/.maximizable, via context.window_visuals(..).
SystemBackdropElement for in-app acrylic surface, placed before foreground siblings.

## Icons
- Symbol enum + SymbolIcon — Segoe Fluent Icons via named symbols.
- FontIcon::new().glyph("\u{e70d}").font_size(..) — full Segoe Fluent Icons by codepoint;
  codepoint must be verified against Microsoft's glyph list, not guessed.
- BitmapIcon exists, no sample usage. ImageIcon takes PNG/SVG from URI/file/embedded bytes.
- InfoBadge::new().value(3) — numeric badge only in sample; dot/icon variants UNVERIFIED.

## Cards — no Card control; Border is the card
Gallery canonical card (sample_card): Border border_thickness 1, corner_radius 8,
background CardBackground, border_brush CardStroke, content Border padding 24
background SolidBackground. Border offers .background/.border_brush/.border_thickness/
.corner_radius/.padding/.child_transitions. Expander exists (.header/.content/.is_expanded).
No Card, SettingsCard, or elevation.

## Typography — no named styles at all
Zero hits for TextBlockStyle/TitleTextBlockStyle/etc across reactor src + samples. No .style()
on TextBlock — only Button::style(ButtonStyle). Hand-roll every level: .font_size,
.font_weight(FontWeight THIN 100 … SEMI_BOLD 600, BOLD 700 … BLACK 900), .font_family,
.character_spacing, .line_height, .foreground, .opacity. Gallery scale: page title 28px
Bold, section 20px SemiBold, card title 14px SemiBold, caption 12px + opacity 0.6.
Define one helper per text role in code and reuse it everywhere.

## Layout — complete
Grid .rows/.columns([Auto, STAR, Pixel, Star]), .row_spacing/.column_spacing, .grid_row/
.grid_column. StackPanel .spacing, .orientation(Horizontal/Vertical). ScrollViewer.
Gallery wraps every page in ScrollViewer > Border(padding 36/24/36/36) > StackPanel(spacing 16).

## Visual states — native defaults only; render state by hand
Zero hits for VisualStateManager/ControlTemplate/DataTemplate. ButtonStyle::{Default,
Accent, Subtle, TextLink} is the only style enum. is_selected(bool) on nav/list items.
Task-manager pattern: draw selection yourself — Border corner_radius 4 whose background is
CardBackground when selected else transparent, plus a 3px Accent bar, Subtle button inside
with hover/pressed backgrounds overridden to transparent. That is the model for rows.

## Animations — theme transitions only
ThemeTransition::{AddDelete, Content, Entrance, Reposition}. Patterns: Border.transitions
([Reposition]), .child_transitions([Content]), StackPanel.children_transitions([AddDelete]),
.opacity_transition/.scale_transition/.translation_transition with Duration. No Storyboard,
no custom/keyframe animations. Entrance UNVERIFIED in practice.

## Cannot be styled
- Custom templates / VisualStateManager / DataTemplate — no API.
- Named text styles — zero hits.
- Shadows/elevation — zero hits for shadow/elevation/ThemeShadow. Depth from CardStroke
  borders + background layering.
- Gradients — Brush is only Theme|Solid(Color).
- Most theme resources — only 8 ThemeBrush first-class; rest is string-keyed ResourceOverrides.
- Per-state colours on arbitrary controls — only via resource-override keys.

## Bottom line
Everything needed for polished Fluent IS available: Mica window + NavigationView, cards as
Border(CardBackground, CardStroke, radius 8, padding), one hand-rolled type scale
(28/20/14/12 + opacity hierarchy), Symbol/FontIcon glyphs, InfoBadge for counts, Expander
for detail sections, state-driven selected-row backgrounds with accent bar, AddDelete/
Content/Reposition transitions. Hard limits: 8 theme brushes, no text styles, no templates/
visual states, no shadows or gradients.
