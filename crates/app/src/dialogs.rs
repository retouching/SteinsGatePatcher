//! What is asked or shown in the middle of the window.

use std::path::Path;

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    Align, FontId, Frame, Label, Layout, Margin, Response, RichText, ScrollArea, Sense, Shape, TextEdit, Ui, pos2, vec2,
};
use sgp_engine::{Info, Problem};

use crate::app::Action;
use crate::language::{self, COMMON, Language};
use crate::theme::{self, Kind};
use crate::widgets::{self, Icon, dialog, field, line_edit, within};

/// Problems shown in each group. The copied list has them all.
const MOST_PROBLEMS: usize = 200;

#[derive(Debug, Clone)]
pub enum Dialog {
    /// What the author of the selected translation should look at.
    Problems,
    /// A translation to create.
    New(Form),
    /// What `patch.toml` says about the translation of the studio.
    Details(Form),
    /// What the translators write for themselves.
    Notes(String),
    /// How an agent can use the studio.
    Agent,
}

/// The details of a translation, while they are written.
#[derive(Debug, Clone, Default)]
pub struct Form {
    pub name: String,
    pub language: String,
    pub version: String,
    /// Separated by commas.
    pub authors: String,
    pub website: String,
    pub description: String,
}

impl Form {
    pub fn of(info: &Info) -> Self {
        Self {
            name: info.name.clone(),
            language: info.language.clone(),
            version: info.version.clone(),
            authors: info.authors.join(", "),
            website: info.website.clone().unwrap_or_default(),
            description: info.description.clone(),
        }
    }

    /// The details, once the needed ones are there.
    pub fn info(&self) -> Option<Info> {
        let text = |text: &str| text.trim().to_owned();
        let authors = self.authors.split(',').map(text).filter(|author| !author.is_empty()).collect();
        let info = Info {
            name: text(&self.name),
            language: text(&self.language),
            version: text(&self.version),
            authors,
            description: text(&self.description),
            website: Some(text(&self.website)).filter(|address| !address.is_empty()),
        };
        let is_code = |code: &str| code.split(['-', '_']).all(|part| !part.is_empty() && part.len() <= 8);
        let is_language = info.language.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
        let is_complete = !info.name.is_empty() && !info.version.is_empty();
        (is_complete && is_language && is_code(&info.language)).then_some(info)
    }
}

/// Shows a dialog, and returns whether it stays open.
pub fn show(
    ui: &Ui,
    t: Language,
    dialog: &mut Dialog,
    problems: &[Problem],
    folder: Option<&Path>,
    actions: &mut Vec<Action>,
) -> bool {
    match dialog {
        Dialog::Problems => show_problems(ui, t, problems, actions),
        Dialog::New(form) => show_form(ui, t, form, true, actions),
        Dialog::Details(form) => show_form(ui, t, form, false, actions),
        Dialog::Notes(notes) => show_notes(ui, t, notes, actions),
        Dialog::Agent => folder.is_some_and(|folder| show_agent(ui, t, folder, actions)),
    }
}

fn show_problems(ui: &Ui, t: Language, problems: &[Problem], actions: &mut Vec<Action>) -> bool {
    let content = |ui: &mut Ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        let (ignored, installed): (Vec<_>, Vec<_>) = problems.iter().partition(|problem| problem.kind.is_ignored());
        for (title, group) in [(t.ignored(), ignored), (t.to_check(), installed)] {
            if group.is_empty() {
                continue;
            }
            ui.add_space(10.0);
            ui.add(Label::new(theme::strong(title)).wrap());
            for problem in group.iter().take(MOST_PROBLEMS) {
                ui.add_space(8.0);
                ui.add(Label::new(RichText::new(t.problem(&problem.kind)).color(theme::TEXT)).wrap());
                ui.add(Label::new(theme::small(language::place(problem))).wrap());
            }
            if group.len() > MOST_PROBLEMS {
                ui.add_space(8.0);
                ui.label(theme::small(t.and_others(group.len() - MOST_PROBLEMS)));
            }
        }
        None
    };
    let mut is_closed = false;
    let buttons = |ui: &mut Ui| {
        is_closed = theme::button(ui, Kind::Secondary, t.close()).clicked();
        if theme::button(ui, Kind::Quiet, t.copy_list()).clicked() {
            actions.push(Action::Copy(t.problem_list(problems)));
        }
    };
    let is_left = dialog(ui, &t.problems(problems.len()), 560.0, content, buttons);
    !is_left && !is_closed
}

/// A new translation, or the details of one that exists.
fn show_form(ui: &Ui, t: Language, form: &mut Form, is_new: bool, actions: &mut Vec<Action>) -> bool {
    let title = if is_new { t.new_title() } else { t.details_title() };
    let is_ready = form.info().is_some();
    let content = |ui: &mut Ui| {
        ui.set_width(ui.available_width());
        ui.add_space(6.0);
        let first = field(ui, t.name_of_it(), line_edit(&mut form.name, t.name_hint()));
        ui.horizontal_top(|ui| {
            let half = (ui.available_width() - 12.0) / 2.0;
            ui.vertical(|ui| {
                ui.set_width(half);
                language_field(ui, t, &mut form.language);
            });
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.set_width(half);
                if is_new {
                    field(ui, t.authors(), line_edit(&mut form.authors, "Okabe, Daru"));
                } else {
                    field(ui, t.version_of_it(), line_edit(&mut form.version, "0.1"));
                }
            });
        });
        // Each of the two columns ends with the space that separates two fields.
        ui.add_space(-ui.spacing().item_spacing.y);
        if !is_new {
            field(ui, t.authors(), line_edit(&mut form.authors, "Okabe, Daru"));
            field(ui, t.website(), line_edit(&mut form.website, "https://"));
            text_area(ui, t.description(), &mut form.description, 92.0);
        }
        if is_new {
            ui.add_space(6.0);
            ui.add(Label::new(theme::body(t.new_help())).wrap());
        }
        Some(first)
    };
    let mut answer = None;
    let buttons = |ui: &mut Ui| {
        ui.add_enabled_ui(is_ready, |ui| {
            let label = if is_new { t.choose_place() } else { t.save() };
            if theme::button(ui, Kind::Primary, label).clicked() {
                answer = Some(true);
            }
        });
        if theme::button(ui, Kind::Quiet, t.cancel()).clicked() {
            answer = Some(false);
        }
    };
    let is_left = dialog(ui, title, 520.0, content, buttons);
    if let (Some(true), Some(info)) = (answer, form.info()) {
        actions.push(if is_new { Action::Create(info) } else { Action::SetDetails(info) });
    }
    answer.is_none() && !is_left
}

/// The code of a language, its name at the right, and the common ones to pick from.
fn language_field(ui: &mut Ui, t: Language, code: &mut String) {
    let area = field(ui, t.language_of_it(), line_edit(code, "fr, de, pt-BR")).rect;
    let (field, button) = area.split_left_right_at_x(area.right() - 36.0);
    let name = language::own_name(code);
    if name != code.as_str() {
        let width = |text: &str| ui.painter().layout_no_wrap(text.to_owned(), FontId::proportional(15.0), theme::TEXT);
        let room = field.width() - width(code).size().x - 30.0;
        let left = field.right() - (width(name).size().x + 1.0).min(room);
        widgets::line_of(ui, theme::body(name).color(theme::FAINT), pos2(left, field.center().y), room);
    }
    let button = within(ui, button, |ui| widgets::icon_button(ui, Icon::Down, t.common_languages()));
    widgets::menu_under(area, &button, |ui| {
        ScrollArea::vertical().auto_shrink([false, true]).max_height(220.0).show(ui, |ui| {
            for (known, name) in COMMON {
                if widgets::menu_item(ui, name).clicked() {
                    *code = known.to_owned();
                }
            }
        });
    });
}

/// A hollow where a longer text is written, under its name.
fn text_area(ui: &mut Ui, name: &str, text: &mut String, height: f32) -> Response {
    let name = ui.label(theme::small(name));
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let edit = TextEdit::multiline(text).text_color(theme::TEXT);
    let margin = Margin::symmetric(12, 9);
    widgets::hollow(ui, rect, |ui| widgets::write_text(ui, name.id, margin, edit)).labelled_by(name.id)
}

fn show_notes(ui: &Ui, t: Language, notes: &mut String, actions: &mut Vec<Action>) -> bool {
    let mut is_closed = false;
    let content = |ui: &mut Ui| {
        ui.set_width(ui.available_width());
        Some(text_area(ui, t.notes_help(), notes, 300.0))
    };
    let buttons = |ui: &mut Ui| is_closed = theme::button(ui, Kind::Secondary, t.close()).clicked();
    let is_left = dialog(ui, t.notes_title(), 620.0, content, buttons);
    if is_closed || is_left {
        actions.push(Action::SetNotes(notes.clone()));
    }
    !is_closed && !is_left
}

/// How to give the studio to an agent.
fn show_agent(ui: &Ui, t: Language, folder: &Path, actions: &mut Vec<Action>) -> bool {
    let program = std::env::current_exe().unwrap_or_else(|_| "SteinsGatePatcher".into());
    let (program, folder) = (program.display().to_string(), folder.display().to_string());
    let command = format!("claude mcp add steins-gate -- \"{program}\" mcp \"{folder}\"");
    let settings = format!(
        "{{\n  \"mcpServers\": {{\n    \"steins-gate\": {{\n      \"command\": {},\n      \"args\": [\"mcp\", {}]\n    }}\n  }}\n}}",
        quoted(&program),
        quoted(&folder)
    );
    let mut is_closed = false;
    let mut copied = None;
    let content = |ui: &mut Ui| {
        ui.set_width(ui.available_width());
        ui.add(Label::new(theme::body(t.agent_help())).wrap());
        ui.add_space(6.0);
        for (name, text) in [(t.for_claude_code(), &command), (t.for_other_agents(), &settings)] {
            let line = vec2(ui.available_width(), 36.0);
            ui.allocate_ui_with_layout(line, Layout::right_to_left(Align::Center), |ui| {
                if theme::button(ui, Kind::Secondary, t.copy()).clicked() {
                    copied = Some(text.clone());
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(Label::new(theme::strong(name)).truncate());
                });
            });
            let background = ui.painter().add(Shape::Noop);
            let shown = Frame::new().inner_margin(vec2(12.0, 9.0)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.add(Label::new(indented(text)).wrap().selectable(true));
            });
            ui.painter().set(background, Shape::rect_filled(shown.response.rect, theme::RADIUS, theme::WALL_TOP));
            ui.add_space(6.0);
        }
        None
    };
    let buttons = |ui: &mut Ui| is_closed = theme::button(ui, Kind::Secondary, t.close()).clicked();
    let is_left = dialog(ui, t.agent_title(), 620.0, content, buttons);
    actions.extend(copied.map(Action::Copy));
    !is_closed && !is_left
}

/// A text of a file, whose lines start far enough from each other to see what is inside of what.
fn indented(text: &str) -> LayoutJob {
    let format = |extra_letter_spacing| TextFormat {
        extra_letter_spacing,
        ..TextFormat::simple(FontId::proportional(13.0), theme::TEXT)
    };
    let mut job = LayoutJob::default();
    for line in text.split_inclusive('\n') {
        let words = line.trim_start_matches(' ');
        job.append(&line[..line.len() - words.len()], 0.0, format(5.0));
        job.append(words, 0.0, format(0.0));
    }
    job
}

/// A text in a JSON file.
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_form_needs_a_name_and_a_language() {
        let mut form = Form { version: "0.1".into(), ..Form::default() };
        assert!(form.info().is_none());
        form.name = " STEINS;GATE en français ".into();
        form.language = "français".into();
        assert!(form.info().is_none());
        form.language = "pt-BR".into();
        form.authors = "Okabe, , Daru ".into();
        let info = form.info().unwrap();
        assert_eq!((info.name.as_str(), info.website), ("STEINS;GATE en français", None));
        assert_eq!(info.authors, ["Okabe", "Daru"]);
        assert_eq!(Form::of(&form.info().unwrap()).info(), form.info());
    }

    #[test]
    fn paths_of_windows_fit_in_json() {
        assert_eq!(quoted(r#"C:\Games\"S;G""#), r#""C:\\Games\\\"S;G\"""#);
    }
}
