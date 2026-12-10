//! One package row in the virtualized list (v2).
//!
//! 56px, two lines: a 32px monogram icon, a friendly display name in Body
//! Strong with the package id in Caption below it, and one horizontal
//! right-hand line — pill safety badge (icon + word + colour, never colour
//! alone), state caption, action button — sized to content (v5: the old
//! stacked right side stretched the pill and clipped the button).
//!
//! Row click = select for the detail pane. Checkbox = mark for batch.
//! Those are two different actions. The selected row draws a CardBackground
//! fill (the task-manager pattern in windows-reactor); the Shell owns all
//! state, so recycling is safe.

use uad_core::{PackageInfo, PackageState, Removal};
use windows_reactor::*;

/// Friendly display name for a package. The debloat list has no friendly
/// name field, so derive one: the description's first line when it reads
/// like a name, otherwise the id's last segment title-cased.
pub fn display_name(pkg: &PackageInfo) -> String {
    if let Some(first) = pkg.description.lines().next() {
        let first = first.trim();
        if !first.is_empty()
            && first.len() <= 48
            && !first.to_lowercase().contains("safe to remove")
            && !first.to_lowercase().contains("removing")
        {
            return first.to_string();
        }
    }
    let last = pkg.id.rsplit('.').next().unwrap_or(&pkg.id);
    let mut out = String::new();
    for (i, ch) in last.chars().enumerate() {
        if i == 0 {
            out.push(ch.to_ascii_uppercase());
        } else if ch == '_' {
            out.push(' ');
        } else {
            out.push(ch);
        }
    }
    out
}

/// Pill badge colours (Fluent semantic fills, used only for badges).
pub fn badge_color(removal: Removal) -> Color {
    match removal {
        Removal::Recommended => Color::rgb(16, 124, 16), // green — safe
        Removal::Advanced => Color::rgb(157, 93, 0),     // amber — caution
        Removal::Expert => Color::rgb(196, 80, 0),       // orange — attention
        Removal::Unsafe => Color::rgb(196, 43, 28),      // red — critical
        Removal::Unlisted | Removal::All => Color::rgb(96, 96, 96),
    }
}

pub fn badge_text(removal: Removal) -> &'static str {
    match removal {
        Removal::Recommended => "✓ Recommended",
        Removal::Advanced => "▲ Advanced",
        Removal::Expert => "⚠ Expert",
        Removal::Unsafe => "✕ Unsafe",
        Removal::Unlisted => "Unlisted",
        Removal::All => "",
    }
}

#[derive(Clone, PartialEq)]
pub enum RowAction {
    Select(String),
    Toggle(String),
    Act(String),
}

#[derive(Clone, PartialEq)]
pub struct RowInput {
    pub package: PackageInfo,
    pub selected: bool,
    pub disable_mode: bool,
    pub on_action: Callback<RowAction>,
}

#[derive(Clone)]
pub enum RowMessage {
    Select,
    Toggle(Option<bool>),
    Act,
}

pub struct PackageRow {
    input: RowInput,
}

impl Component for PackageRow {
    type Input = RowInput;
    type Message = RowMessage;

    fn create(input: &Self::Input, _context: &ComponentContext<Self>) -> Self {
        Self {
            input: input.clone(),
        }
    }

    fn input_changed(&mut self, input: &Self::Input, _context: &ComponentContext<Self>) {
        self.input = input.clone();
    }

    fn update(&mut self, message: Self::Message, _context: &ComponentContext<Self>) {
        let id = self.input.package.id.clone();
        match message {
            RowMessage::Select => self.input.on_action.call(RowAction::Select(id)),
            RowMessage::Toggle(_) => self.input.on_action.call(RowAction::Toggle(id)),
            RowMessage::Act => self.input.on_action.call(RowAction::Act(id)),
        }
    }

    fn view(&self, _input: &Self::Input, context: &mut ViewContext<Self>) -> View {
        let pkg = &self.input.package;
        let action = match pkg.state {
            PackageState::Enabled => {
                if self.input.disable_mode {
                    "Disable"
                } else {
                    "Uninstall"
                }
            }
            PackageState::Disabled => "Enable",
            PackageState::Uninstalled => "Restore",
            PackageState::All => "—",
        };
        let name = display_name(pkg);
        let initial = name.chars().next().unwrap_or('?').to_string();
        let badge = Border::new()
            .corner_radius(10.0)
            .padding(Thickness::new(8.0, 2.0, 8.0, 2.0))
            .background(badge_color(pkg.removal))
            .content(
                TextBlock::new()
                    .text(badge_text(pkg.removal))
                    .font_size(12.0)
                    .font_weight(FontWeight::SEMI_BOLD)
                    .foreground(Color::rgb(255, 255, 255)),
            );
        Border::new()
            .corner_radius(4.0)
            .background(if self.input.selected {
                Brush::from(ThemeBrush::CardBackground)
            } else {
                Color::transparent().into()
            })
            .content(
                Grid::new()
                    .columns([
                        GridLength::Pixel(36.0),
                        GridLength::Pixel(36.0),
                        GridLength::STAR,
                        GridLength::Auto,
                    ])
                    .children((
                        CheckBox::new()
                            .automation_name(format!("Select {} for batch", pkg.id))
                            .is_checked(pkg.selected)
                            .on_is_checked_changed(context.callback(RowMessage::Toggle)),
                        Border::new()
                            .grid_column(1)
                            .width(32.0)
                            .height(32.0)
                            .corner_radius(8.0)
                            .background(ThemeBrush::CardBackground)
                            .border_brush(ThemeBrush::CardStroke)
                            .border_thickness(1.0)
                            .content(
                                TextBlock::new()
                                    .text(initial)
                                    .font_size(16.0)
                                    .font_weight(FontWeight::SEMI_BOLD)
                                    .horizontal_alignment(HorizontalAlignment::Center)
                                    .vertical_alignment(VerticalAlignment::Center),
                            ),
                        Button::new()
                            .grid_column(2)
                            .style(ButtonStyle::Subtle)
                            .on_click(context.message(RowMessage::Select))
                            .content(
                                StackPanel::new().children((
                                    TextBlock::new()
                                        .text(name)
                                        .font_size(14.0)
                                        .font_weight(FontWeight::SEMI_BOLD),
                                    TextBlock::new()
                                        .text(pkg.id.clone())
                                        .font_size(12.0)
                                        .opacity(0.6),
                                )),
                            ),
                        StackPanel::new()
                            .grid_column(3)
                            .orientation(Orientation::Horizontal)
                            .spacing(8.0)
                            .vertical_alignment(VerticalAlignment::Center)
                            .children((
                                badge,
                                TextBlock::new()
                                    .text(pkg.state.label())
                                    .font_size(12.0)
                                    .opacity(0.6),
                                Button::new()
                                    .on_click(context.message(RowMessage::Act))
                                    .content(action),
                            )),
                    )),
            )
            .into()
    }
}
