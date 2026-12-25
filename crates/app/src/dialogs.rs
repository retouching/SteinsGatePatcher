//! What is asked or shown in the middle of the window.

use std::path::Path;

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    Align, FontId, Frame, Key, Label, Layout, Margin, Rect, Response, RichText, ScrollArea, Sense, Shape, TextEdit, Ui,
    pos2, vec2,
};
use sgp_engine::{Info, Location, Problem};

use crate::app::Action;
use crate::button::{self, Button};
use crate::language::{self, COMMON, Language};
use crate::studio::{self, Message, Studio};
use crate::theme;
use crate::update::{self, Release, Update};
use crate::widgets::{self, Answer, Icon, dialog, field};

/// Problems shown in each group. The copied list has them all.
const MOST_PROBLEMS: usize = 200;

#[derive(Debug, Clone)]
pub enum Dialog {
    /// What the author of the selected translation should look at.
    Problems,
    /// A translation to create.
    New(Form),
    /// Someone wants to change the texts of a file, and has a draft that comes from another version.
    OtherDraft { draft: (Location, Info), file: (Location, Info) },
    /// What `patch.toml` says about the translation of the studio.
    Details(Form),
    /// What the translators write for themselves. The studio has it.
    Notes,
    /// How an agent can use the studio.
    Agent,
    /// The window was about to close, and what was written cannot be saved.
    Unsaved,
    /// What the program is and whether there is a newer one, or one of its licenses.
    About(Option<Work>),
}

/// What a license is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Work {
    Program,
    Fonts,
    Libraries,
}

/// What the dialogs tell of the rest of the window.
pub struct Around<'a> {
    /// Those of the selected translation.
    pub problems: &'a [Problem],
    pub update: &'a Update,
    /// The program looks for its next version when it opens.
    pub follows_updates: bool,
    /// No work is in progress.
    pub is_free: bool,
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
    /// What the form had when it opened.
    opened: Info,
    /// Someone tried to go on: what is missing shows.
    is_tried: bool,
    /// Someone is leaving: what was changed is about to be lost.
    is_leaving: bool,
    /// Why the details could not be saved.
    failure: Option<String>,
    /// This has just come, and may be out of view.
    is_new_failure: bool,
    /// How many times it failed: the same words are said again.
    failures: u32,
}

/// What a form cannot do without.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Needed {
    Name,
    Language,
    Version,
}

impl Form {
    /// The form of a translation that does not exist yet.
    pub fn blank() -> Self {
        Self { version: "0.1".into(), ..Self::default() }
    }

    pub fn of(info: &Info) -> Self {
        let form = Self {
            name: info.name.clone(),
            language: info.language.clone(),
            version: info.version.clone(),
            authors: info.authors.join(", "),
            website: info.website.clone().unwrap_or_default(),
            description: info.description.clone(),
            ..Self::default()
        };
        Self { opened: form.written(), ..form }
    }

    /// What was written. A language in its own words gives its code.
    fn written(&self) -> Info {
        let text = |text: &str| text.trim().to_owned();
        Info {
            name: text(&self.name),
            language: language::code_of(&self.language).map_or_else(|| text(&self.language), str::to_owned),
            version: text(&self.version),
            authors: self.authors.split(',').map(text).filter(|author| !author.is_empty()).collect(),
            description: text(&self.description),
            website: Some(text(&self.website)).filter(|address| !address.is_empty()),
        }
    }

    /// The first needed detail that is not there, or is not right.
    fn missing(&self) -> Option<Needed> {
        let info = self.written();
        let is_code = |code: &str| code.split(['-', '_']).all(|part| !part.is_empty() && part.len() <= 8);
        let is_language = info.language.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
        if info.name.is_empty() {
            Some(Needed::Name)
        } else if !is_language || !is_code(&info.language) {
            Some(Needed::Language)
        } else {
            info.version.is_empty().then_some(Needed::Version)
        }
    }

    /// Asks whether to save what was changed. Returns whether something was.
    pub fn asks(&mut self) -> bool {
        self.is_leaving = self.written() != self.opened;
        self.is_leaving
    }

    /// The details, once the needed ones are there.
    pub fn info(&self) -> Option<Info> {
        self.missing().is_none().then(|| self.written())
    }
}

/// Shows a dialog, and returns whether it stays open.
pub fn show(
    ui: &Ui,
    t: Language,
    dialog: &mut Dialog,
    around: &Around,
    studio: Option<&mut Studio>,
    actions: &mut Vec<Action>,
) -> bool {
    match (dialog, studio) {
        (Dialog::Problems, _) => show_problems(ui, t, around.problems),
        (Dialog::New(form), _) => show_form(ui, t, form, None, actions),
        (Dialog::OtherDraft { draft, file }, _) => show_other_draft(ui, t, draft, file, actions),
        (Dialog::Details(form), Some(studio)) => show_form(ui, t, form, Some(studio), actions),
        (Dialog::Notes, Some(studio)) => show_notes(ui, t, studio),
        (Dialog::Agent, Some(studio)) => show_agent(ui, t, studio.folder()),
        (Dialog::Unsaved, Some(studio)) => show_unsaved(ui, t, studio, actions),
        (Dialog::About(view), _) => match *view {
            None => show_about(ui, t, around, view, actions),
            Some(work) => show_licenses(ui, t, view, work),
        },
        (Dialog::Details(_) | Dialog::Notes | Dialog::Agent | Dialog::Unsaved, None) => false,
    }
}

fn show_problems(ui: &Ui, t: Language, problems: &[Problem]) -> bool {
    if problems.is_empty() {
        return false;
    }
    let content = |ui: &mut Ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add(Label::new(theme::body(t.problems_help())).wrap());
        let (ignored, installed): (Vec<_>, Vec<_>) = problems.iter().partition(|problem| problem.kind.is_ignored());
        for (title, group) in [(t.ignored(), ignored), (t.to_check(), installed)] {
            if group.is_empty() {
                continue;
            }
            ui.add_space(14.0);
            let shown = ui.add(Label::new(theme::strong(title)).wrap());
            widgets::is_a_title(&shown, title);
            for problem in group.iter().take(MOST_PROBLEMS) {
                ui.add_space(8.0);
                ui.add(Label::new(theme::body(t.problem(&problem.kind)).color(theme::TEXT)).wrap());
                ui.add(Label::new(theme::small(language::place(problem))).wrap());
            }
            if group.len() > MOST_PROBLEMS {
                ui.add_space(8.0);
                ui.label(theme::small(t.and_others(group.len() - MOST_PROBLEMS)));
            }
        }
        None
    };
    let aside = |ui: &mut Ui| {
        if button::copy(ui, [t.copy_list(), t.list_copied()], "") {
            ui.ctx().copy_text(t.problem_list(problems));
        }
    };
    dialog(ui, ("problems", &t.problems(problems.len())), 560.0, content, aside, (Button::new(t.close()), None))
        .is_none()
}

/// A new translation, or the details of the one of the studio.
fn show_form(ui: &Ui, t: Language, form: &mut Form, studio: Option<&mut Studio>, actions: &mut Vec<Action>) -> bool {
    let is_new = studio.is_none();
    let title = if is_new { t.new_title() } else { t.details_title() };
    let is_leaving = form.is_leaving;
    let missing = form.missing().filter(|_| form.is_tried);
    let wrong = |needed, words| (missing == Some(needed)).then_some(words);
    let [mut name, mut language, mut version] = [None, None, None];
    // Whether the keyboard is on a line, and whether something was typed.
    let (mut is_on_a_line, mut is_typed) = (false, false);
    let content = |ui: &mut Ui| {
        let mut line = |ui: &mut Ui, about: &str, wrong: Option<&str>, text: &mut String, hint: &str| {
            let response = field(ui, about, wrong, widgets::line_edit(text, hint).return_key(None));
            is_on_a_line |= response.has_focus();
            is_typed |= response.changed();
            response
        };
        ui.set_width(ui.available_width());
        if !is_new {
            ui.add(Label::new(theme::body(t.same_name_help())).wrap());
        }
        ui.add_space(6.0);
        let first = line(ui, t.name_of_it(), wrong(Needed::Name, t.write_a_name()), &mut form.name, t.name_hint());
        name = Some(first.clone());
        ui.horizontal_top(|ui| {
            let half = (ui.available_width() - 12.0) / 2.0;
            ui.vertical(|ui| {
                ui.set_width(half);
                let wrong = wrong(Needed::Language, t.write_a_code());
                let response = line(ui, t.language_of_it(), wrong, &mut form.language, "fr, de, pt-BR");
                own_name_of_the_language(ui, t, response.rect, &mut form.language);
                language = Some(response);
            });
            ui.add_space(4.0);
            ui.vertical(|ui| {
                ui.set_width(half);
                if is_new {
                    line(ui, t.authors(), None, &mut form.authors, "Okabe, Daru");
                } else {
                    let wrong = wrong(Needed::Version, t.write_a_version());
                    version = Some(line(ui, t.version_of_it(), wrong, &mut form.version, "0.1"));
                }
            });
        });
        // Each of the two columns ends with the space that separates two fields.
        ui.add_space(-ui.spacing().item_spacing.y);
        if !is_new {
            line(ui, t.authors(), None, &mut form.authors, "Okabe, Daru");
            line(ui, t.website(), None, &mut form.website, "https://");
            is_typed |= text_area(ui, theme::small(t.description()), &mut form.description, 92.0).changed();
        }
        if is_new {
            ui.add_space(6.0);
            ui.add(Label::new(theme::body(t.new_help())).wrap());
        }
        if let Some(failure) = &form.failure {
            ui.add_space(6.0);
            let shown = ui.add(Label::new(theme::body(failure).color(theme::BAD)).wrap());
            if std::mem::take(&mut form.is_new_failure) {
                shown.scroll_to_me(None);
            }
        }
        (!is_leaving).then_some(first)
    };
    let aside = |ui: &mut Ui| {
        widgets::announce(ui, "changes", if is_leaving { t.save_changes() } else { "" }, false);
        let failure = format!("failure {}", form.failures);
        widgets::announce(ui, &failure, form.failure.as_deref().unwrap_or_default(), true);
        if is_leaving {
            ui.add(Label::new(theme::strong(t.save_changes())).extend());
        }
    };
    let main = Button::main(if is_new { t.start() } else { t.save() });
    let way_out = if is_leaving { t.do_not_save() } else { t.cancel() };
    let mut answer = dialog(ui, ("form", title), 520.0, content, aside, (Button::new(way_out), Some(main)));
    if is_on_a_line && ui.input(|input| input.key_pressed(Key::Enter)) {
        answer = Some(Answer::Main);
    }
    form.is_leaving &= !is_typed;
    match answer {
        Some(Answer::Main) => {
            if let Some(info) = form.info() {
                let Some(studio) = studio else {
                    actions.push(Action::Create(info));
                    return false;
                };
                form.failure = studio.set_info(&form.opened, &info).err().map(|error| t.error_in_the_studio(&error));
                (form.is_new_failure, form.is_leaving) = (form.failure.is_some(), false);
                form.failures += 1;
                return form.is_new_failure;
            }
            (form.is_tried, form.is_leaving) = (true, false);
            let wanted = match form.missing() {
                Some(Needed::Name) => name,
                Some(Needed::Language) => language,
                Some(Needed::Version) | None => version,
            };
            wanted.inspect(Response::request_focus);
            true
        }
        Some(Answer::WayOut) => false,
        // Nothing is lost without a word. A new translation comes back the next time as it was left.
        Some(Answer::Escape) if !is_new && form.written() != form.opened => {
            form.is_leaving = !is_leaving;
            // The dialog gives the keyboard to what comes first now.
            ui.memory_mut(|memory| memory.focused().inspect(|&id| memory.surrender_focus(id)));
            true
        }
        Some(Answer::Escape) => false,
        None => true,
    }
}

/// The name of a language in the field of its code, at the right, and the common ones to pick from.
fn own_name_of_the_language(ui: &mut Ui, t: Language, area: Rect, code: &mut String) {
    let field = area.with_max_x(area.right() - 36.0);
    let name = language::own_name(code);
    if name != code.as_str() {
        let width = |text: &str| ui.painter().layout_no_wrap(text.to_owned(), FontId::proportional(15.0), theme::TEXT);
        let room = field.width() - width(code).size().x - 30.0;
        let left = field.right() - (width(name).size().x + 1.0).min(room);
        widgets::line_of(ui, RichText::new(name).color(theme::FAINT), pos2(left, field.center().y), room);
    }
    let button = widgets::icon_in_a_field(ui, area, Icon::Down, t.common_languages());
    widgets::menu_under(area, &button, t.common_languages(), |ui| {
        // Half a line at the end shows that the list goes on.
        ScrollArea::vertical().auto_shrink([false, true]).max_height(242.0).show(ui, |ui| {
            for (known, name) in COMMON {
                if widgets::menu_item(ui, true, name).clicked() {
                    *code = known.to_owned();
                }
            }
        });
    });
}

/// A hollow where a longer text is written, under its name.
fn text_area(ui: &mut Ui, name: RichText, text: &mut String, height: f32) -> Response {
    let name = ui.add(Label::new(name).wrap().sense(Sense::CLICK));
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let edit = TextEdit::multiline(text).text_color(theme::TEXT);
    let margin = Margin::symmetric(12, 9);
    let response = widgets::hollow(ui, rect, false, |ui| widgets::write_text(ui, name.id, margin, edit));
    if name.clicked() {
        response.request_focus();
    }
    response.labelled_by(name.id)
}

/// The notes are saved as they are typed, like the texts.
fn show_notes(ui: &Ui, t: Language, studio: &mut Studio) -> bool {
    let mut notes = studio.notes().to_owned();
    let (state, color) = studio::state(studio, t);
    let mut is_typed = false;
    let content = |ui: &mut Ui| {
        ui.set_width(ui.available_width());
        let height = (ui.ctx().content_rect().height() - 260.0).clamp(80.0, 300.0);
        let response = text_area(ui, theme::body(t.notes_help()), &mut notes, height);
        is_typed = response.changed();
        Some(response)
    };
    let aside = |ui: &mut Ui| _ = ui.label(theme::small(state).color(color));
    let is_left =
        dialog(ui, ("notes", t.notes_title()), 620.0, content, aside, (Button::new(t.close()), None)).is_some();
    if is_typed {
        studio.write_notes(notes);
    }
    if is_left {
        studio.close_notes();
    }
    !is_left
}

/// What to go on from: the draft, or a file that has another version.
fn show_other_draft(
    ui: &Ui,
    t: Language,
    (draft, theirs): &(Location, Info),
    (file, info): &(Location, Info),
    actions: &mut Vec<Action>,
) -> bool {
    let content = |ui: &mut Ui| {
        ui.set_width(ui.available_width());
        ui.add(Label::new(theme::body(t.other_draft_help(&theirs.version, &info.version))).wrap());
        None
    };
    let mut opens_the_draft = false;
    let aside = |ui: &mut Ui| opens_the_draft = ui.add(Button::new(t.open_draft())).clicked();
    let answers = (Button::new(t.cancel()), Some(Button::main(t.start_from_file())));
    let answer = dialog(ui, ("other draft", t.other_draft()), 520.0, content, aside, answers);
    if opens_the_draft {
        actions.push(Action::Edit(draft.clone()));
    } else if answer == Some(Answer::Main) {
        actions.push(Action::Unpack(file.clone(), info.clone()));
    }
    answer.is_none() && !opens_the_draft
}

/// What to do when the window closes with texts that cannot be saved.
fn show_unsaved(ui: &Ui, t: Language, studio: &mut Studio, actions: &mut Vec<Action>) -> bool {
    if studio.is_saved() && !studio.holds_a_picture() {
        // The studio has tried again meanwhile.
        actions.push(Action::Quit);
        return false;
    }
    let (title, reason, lost) = match (&studio.unsaved, &studio.message) {
        (None, Some(Message::NotPutBack(_, error))) => (t.not_put_back(), t.error_in_the_studio(error), None),
        (unsaved, _) => {
            let reason = unsaved.as_ref().map_or_default(|error| t.error_in_the_studio(error));
            let mut lost = t.would_be_lost(studio.project.changes(), studio.has_unsaved_notes());
            if studio.holds_a_picture() {
                lost += &format!("\n{}.", t.not_put_back());
            }
            (t.not_saved_title(), reason, Some(lost))
        }
    };
    let content = |ui: &mut Ui| {
        ui.set_width(ui.available_width());
        ui.add(Label::new(theme::body(reason).color(theme::TEXT)).wrap());
        if let Some(lost) = lost {
            ui.add(Label::new(theme::body(lost)).wrap());
        }
        None
    };
    let mut quits = false;
    let aside = |ui: &mut Ui| quits = ui.add(Button::new(t.quit_anyway())).clicked();
    let answers = (Button::back(t.back_to_the_studio()), Some(Button::main(t.try_again())));
    let answer = dialog(ui, ("unsaved", title), 520.0, content, aside, answers);
    match answer {
        _ if quits => actions.push(Action::Quit),
        Some(Answer::Main) => actions.push(Action::SaveAndQuit),
        Some(_) if !studio.is_saved() => studio.tell(Message::NotSaved),
        _ => {}
    }
    answer.is_none() && !quits
}

/// How to give the studio to an agent.
fn show_agent(ui: &Ui, t: Language, folder: &Path) -> bool {
    let program = std::env::current_exe().unwrap_or_else(|_| "SteinsGatePatcher".into());
    let (program, folder) = (program.display().to_string(), folder.display().to_string());
    let command = format!("claude mcp add steins-gate -- \"{program}\" mcp \"{folder}\"");
    let settings = format!(
        "{{\n  \"mcpServers\": {{\n    \"steins-gate\": {{\n      \"command\": {},\n      \"args\": [\"mcp\", {}]\n    }}\n  }}\n}}",
        quoted(&program),
        quoted(&folder)
    );
    let content = |ui: &mut Ui| {
        ui.set_width(ui.available_width());
        ui.add(Label::new(theme::body(t.agent_help())).wrap());
        ui.add_space(6.0);
        for (name, text) in [(t.for_claude_code(), &command), (t.for_other_agents(), &settings)] {
            let line = vec2(ui.available_width(), button::HEIGHT);
            ui.allocate_ui_with_layout(line, Layout::right_to_left(Align::Center), |ui| {
                if button::copy(ui, [t.copy(), t.copied()], name) {
                    ui.ctx().copy_text(text.clone());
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
    dialog(ui, ("agent", t.agent_title()), 620.0, content, |_| {}, (Button::new(t.close()), None)).is_none()
}

/// What the program is: its version, the next one, who made it.
fn show_about(ui: &Ui, t: Language, around: &Around, view: &mut Option<Work>, actions: &mut Vec<Action>) -> bool {
    let Around { update, follows_updates, is_free, .. } = *around;
    let mut follow = None;
    let content = |ui: &mut Ui| {
        ui.set_width(ui.available_width());
        if let Some(state) = t.update_state(update) {
            let mut news = match update {
                Update::Out(release) => Some(release.page()),
                _ => None,
            };
            ui.horizontal(|ui| {
                if update.next().is_some() {
                    let (place, _) = ui.allocate_exact_size(vec2(14.0, 20.0), Sense::hover());
                    widgets::lamp(ui.painter(), place.center(), true);
                }
                ui.add(Label::new(theme::body(&state).color(theme::TEXT)).wrap());
                ui.add_space(8.0);
                let has_room = widgets::width_of_a_link(ui, t.what_is_new()) <= ui.available_width();
                if let Some(page) = news.take_if(|_| has_room) {
                    widgets::link(ui, t.what_is_new(), &page);
                }
            });
            if let Some(page) = news {
                widgets::link(ui, t.what_is_new(), &page);
            }
            widgets::announce(ui, "update", &state, false);
        }
        if widgets::switch(ui, true, t.follow_the_updates(), follows_updates).clicked() {
            follow = Some(Action::Follow(!follows_updates));
        }
        ui.add_space(8.0);
        ui.add(Label::new(theme::body(t.zoom_help())).wrap());
        ui.add_space(8.0);
        ui.add(Label::new(theme::body(t.about_help())).wrap());
        widgets::link(ui, t.source_code(), env!("CARGO_PKG_REPOSITORY"));
        None
    };
    let next = match update {
        Update::Out(Release { file: Some(_), .. }) => Some((Button::main(t.update_and_relaunch()), Action::Update)),
        Update::Out(release) => {
            Some((Button::main(t.download_page()).opens_the_browser(), Action::Browse(release.page())))
        }
        Update::InPlace { .. } => Some((Button::main(t.relaunch()), Action::Restart)),
        Update::Unknown => Some((Button::main(t.look_for_updates()), Action::Look)),
        Update::Unreachable => Some((Button::main(t.try_again()), Action::Look)),
        Update::Looking(_) | Update::Latest => None,
    };
    let (main, action) = next.unzip();
    let main = main.map(|main| main.unless((!is_free).then_some(t.wait())));
    let mut reads = false;
    let aside = |ui: &mut Ui| reads = ui.add(Button::new(t.licenses())).clicked();
    let title = format!("{} {}", update::NAME, update::VERSION);
    let answer = dialog(ui, ("about", &title), 540.0, content, aside, (Button::new(t.close()), main));
    if reads {
        *view = Some(Work::Program);
    }
    actions.extend(follow);
    if answer != Some(Answer::Main) {
        return answer.is_none();
    }
    // What was found shows here, and the rest shows on the page.
    let stays = matches!(action, Some(Action::Look));
    actions.extend(action);
    stays
}

/// The licenses of all that is in the file of the program.
fn show_licenses(ui: &Ui, t: Language, view: &mut Option<Work>, work: Work) -> bool {
    let mut chosen = None;
    let content = |ui: &mut Ui| {
        ui.set_width(ui.available_width());
        let top = ui.cursor().top();
        let works = [(Work::Program, update::NAME), (Work::Fonts, t.fonts()), (Work::Libraries, t.libraries())];
        chosen = widgets::band(ui, button::HEIGHT, |ui, area| widgets::choice(ui, area, t.licenses(), work, &works));
        let (text, name) = match work {
            Work::Program => (include_str!("../../../LICENSE"), works[0].1),
            Work::Fonts => (include_str!("../assets/fonts/LICENSE.txt"), works[1].1),
            // From `scripts/licenses.py`.
            Work::Libraries => (include_str!("../assets/licenses.txt"), works[2].1),
        };
        let height = widgets::room_in_a_dialog(ui) - (ui.cursor().top() - top);
        Some(widgets::long_text(ui, name, with_titles(text), height.clamp(90.0, 380.0)))
    };
    let answer = dialog(ui, ("licenses", t.licenses()), 640.0, content, |_| {}, (Button::back(t.back()), None));
    *view = answer.is_none().then(|| chosen.unwrap_or(work));
    true
}

/// A license, whose titles start with `# ` or are in the middle of the line.
fn with_titles(text: &str) -> LayoutJob {
    const MIDDLE: &str = "            ";
    let plain = TextFormat::simple(FontId::proportional(13.0), theme::SOFT);
    let title = TextFormat::simple(FontId::new(13.0, theme::medium()), theme::TEXT);
    let mut job = LayoutJob::default();
    for line in text.split_inclusive('\n') {
        match line.strip_prefix("# ").or_else(|| line.strip_prefix(MIDDLE)) {
            Some(words) => job.append(words.trim_start(), 0.0, title.clone()),
            None => job.append(line, 0.0, plain.clone()),
        }
    }
    job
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
        let mut form = Form::blank();
        assert_eq!((form.info(), form.missing()), (None, Some(Needed::Name)));
        form.name = " STEINS;GATE en français ".into();
        form.language = "portugais".into();
        assert_eq!((form.info(), form.missing()), (None, Some(Needed::Language)));
        form.language = "Português (Brasil)".into();
        form.authors = "Okabe, , Daru ".into();
        let info = form.info().unwrap();
        assert_eq!((info.name.as_str(), info.website), ("STEINS;GATE en français", None));
        assert_eq!((info.language.as_str(), info.authors), ("pt-BR", vec!["Okabe".into(), "Daru".into()]));
        assert_eq!(Form::of(&form.info().unwrap()).info(), form.info());
        form.version.clear();
        assert_eq!(form.missing(), Some(Needed::Version));
    }

    #[test]
    fn paths_of_windows_fit_in_json() {
        assert_eq!(quoted(r#"C:\Games\"S;G""#), r#""C:\\Games\\\"S;G\"""#);
    }
}
