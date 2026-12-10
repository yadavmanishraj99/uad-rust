//! One package row in the virtualized list.
//!
//! Row click = select for the detail pane. Checkbox = mark for batch.
//! Those are two different actions, kept visually and behaviourally distinct
//! (Fluent list/details guidance). The row keeps no state of its own beyond
//! its input — the Shell owns selection — so recycling is safe.

use uad_core::{PackageInfo, PackageState};
use windows_reactor::*;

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
        let badge = format!("{} · {}", pkg.removal, pkg.state);
        Grid::new()
            .columns([
                GridLength::Pixel(36.0),
                GridLength::STAR,
                GridLength::Pixel(110.0),
            ])
            .children((
                CheckBox::new()
                    .is_checked(pkg.selected)
                    .on_is_checked_changed(context.callback(RowMessage::Toggle)),
                Button::new()
                    .grid_column(1)
                    .on_click(context.message(RowMessage::Select))
                    .content(
                        StackPanel::new().children((
                            TextBlock::new().text(pkg.id.clone()),
                            TextBlock::new()
                                .text(if pkg.description.is_empty() {
                                    "[No description]".to_string()
                                } else {
                                    pkg.description.clone()
                                })
                                .text_wrapping(TextWrapping::Wrap),
                        )),
                    ),
                StackPanel::new().grid_column(2).children((
                    TextBlock::new().text(badge),
                    Button::new()
                        .on_click(context.message(RowMessage::Act))
                        .content(action),
                )),
            ))
            .into()
    }
}
