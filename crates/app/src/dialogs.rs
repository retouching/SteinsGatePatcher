//! What is asked or shown in the middle of the window.

use std::path::Path;

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{
    Align, Color32, FontId, Frame, Label, Layout, Margin, Rect, Response, RichText, ScrollArea, Sense, Shape, Stroke,
    StrokeKind, TextEdit, Ui, Vec2, WidgetInfo, accesskit::Role, pos2, vec2,
};
use sgp_engine::{Edition, Info, Location, Problem, Way, web_address};

use crate::app::Action;
use crate::button::{self, Button};
use crate::discord::{self, Activity};
use crate::language::{self, COMMON, Language};
use crate::studio::{self, Message, Studio};
use crate::theme;
use crate::update::{self, Release, Update};
use crate::view::is_one_click;
use crate::widgets::{self, Answer, Choices, Icon, dialog, field};

/// Problems shown in each group. The copied list has them all.
const MOST_PROBLEMS: usize = 200;
/// Width of what is read or filled in at a glance, and of the long texts and lists.
const NARROW: f32 = 540.0;
const WIDE: f32 = 620.0;

#[derive(Debug, Clone)]
pub enum Dialog {
    /// What the author of the selected translation should look at.
    Problems,
    /// A translation to create.
    New(Form),
    /// Someone wants to change the texts of a file, and has a draft that comes from another version.
    OtherDraft { draft: (Location, Info), file: (Location, Info) },
    /// A translation to install, which was made from another language than the one of the game.
    OtherLanguage { translation: (Location, Info), game: Edition },
    /// How the lines of a translation to install get in the videos. Without a translation, it is the one of the studio.
    Videos { translation: Option<(Location, Info)>, way: Way },
    /// What `patch.toml` says about the translation of the studio.
    Details(Form),
    /// What the translators write for themselves. The studio has it.
    Notes,
    /// How an agent can use the studio.
    Agent,
    /// What Discord shows of the studio.
    Discord,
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
    /// The language of the game, which a new translation starts from.
    pub edition: Option<Edition>,
    /// Those of the selected translation.
    pub problems: &'a [Problem],
    pub update: &'a Update,
    /// The program looks for its next version when it opens.
    pub follows_updates: bool,
    /// Discord shows what is open in the studio.
    pub is_on_discord: bool,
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
    /// The language of the game that it translates. Only the game tells.
    edition: Edition,
    /// What the form had when it opened.
    opened: Info,
    /// Someone tried to go on: what is missing shows.
    is_tried: bool,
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
            edition: info.edition,
            ..Self::default()
        };
        Self { opened: form.written(), ..form }
    }

    /// What was written. A language in its own words gives its code.
    pub fn written(&self) -> Info {
        let text = |text: &str| text.trim().to_owned();
        Info {
            name: text(&self.name),
            language: language::code_of(&self.language).map_or_else(|| text(&self.language), str::to_owned),
            version: text(&self.version),
            authors: self.authors.split(',').map(text).filter(|author| !author.is_empty()).collect(),
            description: text(&self.description),
            website: Some(web_address(&self.website)).filter(|address| !address.is_empty()),
            edition: self.edition,
        }
    }

    /// The first needed detail that is not there, or is not right.
    fn missing(&self) -> Option<Needed> {
        let info = self.written();
        if info.name.is_empty() {
            Some(Needed::Name)
        } else if !self.accepts(&info.language) {
            Some(Needed::Language)
        } else {
            info.version.is_empty().then_some(Needed::Version)
        }
    }

    /// Whether this can be the language. The one that the translation already has stays right: its players have it.
    fn accepts(&self, language: &str) -> bool {
        is_a_language(language) || !language.is_empty() && language == self.opened.language
    }

    /// The details, once the needed ones are there.
    pub fn info(&self) -> Option<Info> {
        self.missing().is_none().then(|| self.written())
    }

    /// The details to save while they are written: a needed one that is not there stays as it was when the form opened.
    fn to_save(&self) -> Info {
        let mut info = self.written();
        for (is_missing, detail, opened) in [
            (info.name.is_empty(), &mut info.name, &self.opened.name),
            (!self.accepts(&info.language), &mut info.language, &self.opened.language),
            (info.version.is_empty(), &mut info.version, &self.opened.version),
        ] {
            if is_missing {
                detail.clone_from(opened);
            }
        }
        info
    }
}

/// Whether this can be the code of a language, such as `fr` or `pt-BR`. The names of the languages are longer.
fn is_a_language(code: &str) -> bool {
    let is_first = |part: &str| matches!(part.len(), 2 | 3) && part.chars().all(|c| c.is_ascii_alphabetic());
    let is_next = |part: &str| matches!(part.len(), 1..=8) && part.chars().all(|c| c.is_ascii_alphanumeric());
    let mut parts = code.split(['-', '_']);
    parts.next().is_some_and(is_first) && parts.all(is_next)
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
        (Dialog::New(form), _) => {
            form.edition = around.edition.unwrap_or(form.edition);
            show_form(ui, t, form, None, actions)
        }
        (Dialog::OtherDraft { draft, file }, _) => show_other_draft(ui, t, draft, file, actions),
        (Dialog::OtherLanguage { translation, game }, _) => show_other_language(ui, t, translation, *game, actions),
        (Dialog::Videos { translation, way }, _) => show_videos(ui, t, translation, way, actions),
        (Dialog::Details(form), Some(studio)) => show_form(ui, t, form, Some(studio), actions),
        (Dialog::Notes, Some(studio)) => show_notes(ui, t, studio),
        (Dialog::Agent, Some(studio)) => show_agent(ui, t, studio.folder()),
        (Dialog::Discord, Some(studio)) => show_discord(ui, t, studio, around.is_on_discord, actions),
        (Dialog::Unsaved, Some(studio)) => show_unsaved(ui, t, studio, actions),
        (Dialog::About(view), _) => match *view {
            None => show_about(ui, t, around, view, actions),
            Some(work) => show_licenses(ui, t, view, work),
        },
        (Dialog::Details(_) | Dialog::Notes | Dialog::Agent | Dialog::Discord | Dialog::Unsaved, None) => false,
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
    dialog(ui, ("problems", &t.problems(problems.len())), WIDE, content, aside, (Button::new(t.close()), None))
        .is_none()
}

/// A new translation, or the details of the one of the studio, which are saved as they are typed.
fn show_form(ui: &Ui, t: Language, form: &mut Form, studio: Option<&mut Studio>, actions: &mut Vec<Action>) -> bool {
    let is_new = studio.is_none();
    let state = studio.as_deref().map(|studio| {
        let (words, color) = studio::state(studio, t);
        // What is needed stays as it was until there is something in its place.
        let words = match form.missing().filter(|_| studio.is_saved()) {
            Some(Needed::Name) => t.saved_with_the_name(),
            Some(Needed::Language) => t.saved_with_the_language(),
            Some(Needed::Version) => t.saved_with_the_version(),
            None => words,
        };
        (words, color)
    });
    let missing = form.missing().filter(|_| form.is_tried);
    let wrong = |needed, words| (missing == Some(needed)).then_some(words);
    let [mut name, mut language, mut version] = [None, None, None];
    let mut is_on_a_line = false;
    let content = |ui: &mut Ui| {
        let mut line = |ui: &mut Ui, about: &str, wrong: Option<&str>, text: &mut String, hint: &str| {
            let response = field(ui, about, wrong, widgets::line_edit(text, hint).return_key(None));
            is_on_a_line |= response.has_focus();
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
        if is_new {
            ui.add_space(6.0);
            ui.add(Label::new(theme::body(t.new_help())).wrap());
            ui.add(Label::new(theme::body(t.starts_from(form.edition))).wrap());
        } else {
            line(ui, t.authors(), None, &mut form.authors, "Okabe, Daru");
            line(ui, t.website(), None, &mut form.website, "https://");
            text_area(ui, theme::small(t.description()), &mut form.description, 92.0);
        }
        Some(first)
    };
    let aside = |ui: &mut Ui| show_state(ui, state);
    let (title, answers) = if is_new {
        (t.new_title(), (Button::new(t.cancel()), Some(Button::main(t.start()))))
    } else {
        (t.details_title(), (Button::new(t.close()), None))
    };
    let answer = dialog(ui, ("form", title), NARROW, content, aside, answers);
    let is_entered = is_on_a_line && widgets::is_entered(ui);
    let missing = form.missing();
    let goes_on = if let Some(studio) = studio {
        studio.write_details(form.to_save());
        // Whoever leaves sees once what is missing. It then stays as it was.
        let is_left = answer.is_some() || is_entered;
        if is_left && (missing.is_none() || form.is_tried) {
            studio.close_details();
            return false;
        }
        is_left
    } else if answer == Some(Answer::Main) || is_entered {
        if let Some(info) = form.info() {
            actions.push(Action::Create(info));
            return false;
        }
        true
    } else if answer.is_some() {
        // It comes back the next time as it was left.
        return false;
    } else {
        false
    };
    if goes_on {
        form.is_tried = true;
        let wanted = match missing {
            Some(Needed::Name) => name,
            Some(Needed::Language) => language,
            Some(Needed::Version) | None => version,
        };
        wanted.inspect(Response::request_focus);
    }
    true
}

/// Whether what is written in a dialog is on the disk.
fn show_state(ui: &mut Ui, state: Option<(&str, Color32)>) {
    if let Some((words, color)) = state {
        ui.label(theme::small(words).color(color));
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
    let state = studio::state(studio, t);
    let mut is_typed = false;
    let content = |ui: &mut Ui| {
        ui.set_width(ui.available_width());
        let height = (ui.ctx().content_rect().height() - 260.0).clamp(80.0, 300.0);
        let response = text_area(ui, theme::body(t.notes_help()), &mut notes, height);
        is_typed = response.changed();
        Some(response)
    };
    let aside = |ui: &mut Ui| show_state(ui, Some(state));
    let is_left =
        dialog(ui, ("notes", t.notes_title()), WIDE, content, aside, (Button::new(t.close()), None)).is_some();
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
    let answer = dialog(ui, ("other draft", t.other_draft()), NARROW, content, aside, answers);
    if opens_the_draft {
        actions.push(Action::GoOn(draft.clone(), file.clone()));
    } else if answer == Some(Answer::Main) {
        actions.push(Action::Unpack(file.clone(), info.clone()));
    }
    answer.is_none() && !opens_the_draft
}

/// Whether to install a translation in a game that has another language than the one that it was made from.
fn show_other_language(
    ui: &Ui,
    t: Language,
    (location, info): &(Location, Info),
    game: Edition,
    actions: &mut Vec<Action>,
) -> bool {
    let content = |ui: &mut Ui| {
        ui.set_width(ui.available_width());
        ui.add(Label::new(theme::body(t.other_language_help(info.edition, game))).wrap());
        None
    };
    let answers = (Button::new(t.cancel()), Some(Button::main(t.go_on())));
    let answer = dialog(ui, ("other language", t.other_language()), NARROW, content, |_| {}, answers);
    if answer == Some(Answer::Main) {
        actions.push(Action::InstallAnyway(location.clone(), info.clone()));
    }
    answer.is_none()
}

/// How the lines get in the videos.
fn show_videos(
    ui: &Ui,
    t: Language,
    translation: &Option<(Location, Info)>,
    way: &mut Way,
    actions: &mut Vec<Action>,
) -> bool {
    let mut chosen = None;
    let content = |ui: &mut Ui| {
        ui.set_width(ui.available_width());
        ui.add_space(4.0);
        chosen = choice_of_a_way(ui, t, *way);
        // Enter installs: most players have nothing to change.
        None
    };
    let answers = (Button::new(t.cancel()), Some(Button::main(t.install())));
    let answer = dialog(ui, ("videos", t.text_of_the_videos()), NARROW, content, |_| {}, answers);
    *way = chosen.unwrap_or(*way);
    if answer == Some(Answer::Main) {
        actions.push(Action::InstallThisWay(translation.clone(), *way));
    }
    answer.is_none()
}

/// The two ways, one above the other, each with what it changes for the player. Returns the new one, if there is one.
fn choice_of_a_way(ui: &mut Ui, t: Language, current: Way) -> Option<Way> {
    /// Where the words are, from the corner of their place: the light of the current one is before them.
    const START: Vec2 = vec2(34.0, 11.0);
    /// Height of the name, and room between the two places.
    const NAME: f32 = 24.0;
    const GAP: f32 = 8.0;
    let ways = [
        (Way::Burned, t.burned_in_the_videos(), t.burned_in_the_videos_help()),
        (Way::Shown, t.shown_by_the_game(), t.shown_by_the_game_help()),
    ];
    let width = ui.available_width();
    let helps = ways.map(|(.., help)| widgets::lines_of(ui, theme::body(help), width - START.x - 14.0, usize::MAX));
    let heights = helps.each_ref().map(|help| 2.0 * START.y + NAME + help.size().y);
    let (id, area) = ui.allocate_space(vec2(width, heights.iter().sum::<f32>() + GAP));
    let mut top = area.top();
    Choices::show(ui, (id, area), (Role::RadioGroup, t.text_of_the_videos()), |ui, group| {
        let at = ways.iter().position(|&(way, ..)| way == current);
        let mut chosen = group.moved(ui, at, ways.len(), widgets::Way::Down).map(|number| ways[number].0);
        for ((way, name, words), (help, height)) in ways.into_iter().zip(helps.into_iter().zip(heights)) {
            let place = Rect::from_min_size(pos2(area.left(), top), vec2(width, height));
            top = place.bottom() + GAP;
            let line = ui.interact(place, id.with(name), Sense::CLICK);
            let is_current = way == current;
            line.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, is_current, format!("{name}. {words}")));
            let edge = Stroke::new(1.0, theme::CASE_EDGE);
            ui.painter().rect_stroke(place, theme::INSIDE, edge, StrokeKind::Inside);
            widgets::line_back(ui, &line, is_current);
            let start = place.min + START;
            widgets::lamp(ui.painter(), pos2(place.left() + 17.0, start.y + 9.0), is_current);
            widgets::line_of(ui, theme::strong(name), pos2(start.x, start.y + 9.0), width);
            ui.painter().galley(start + vec2(0.0, NAME), help, theme::SOFT);
            if is_current {
                group.mark(ui, &line, theme::INSIDE);
            } else if is_one_click(&line) {
                chosen = Some(way);
            }
        }
        chosen
    })
}

/// What to do when the window closes with texts that cannot be saved.
fn show_unsaved(ui: &Ui, t: Language, studio: &mut Studio, actions: &mut Vec<Action>) -> bool {
    if studio.is_saved() && !studio.holds_a_picture() {
        // The studio has tried again meanwhile.
        actions.push(Action::Quit);
        return false;
    }
    let (title, reason, lost) = match (&studio.unsaved, studio.refusal()) {
        (None, Some(error)) => (t.not_put_back(), t.error_in_the_studio(error), t.picture_would_be_lost().to_owned()),
        (unsaved, _) => {
            let reason = unsaved.as_ref().map_or_default(|error| t.error_in_the_studio(error));
            let others = [studio.has_unsaved_details(), studio.has_unsaved_notes()];
            let mut lost = t.would_be_lost(studio.project.changes(), studio.videos.changes(), others);
            if studio.holds_a_picture() {
                lost += &format!("\n{}", t.picture_would_be_lost());
            }
            (t.not_saved_title(), reason, lost)
        }
    };
    let content = |ui: &mut Ui| {
        ui.set_width(ui.available_width());
        ui.add(Label::new(theme::body(reason).color(theme::TEXT)).wrap());
        ui.add(Label::new(theme::body(lost)).wrap());
        None
    };
    let mut quits = false;
    let aside = |ui: &mut Ui| quits = ui.add(Button::new(t.quit_anyway())).clicked();
    let answers = (Button::back(t.back_to_the_studio()), Some(Button::main(t.try_again())));
    let answer = dialog(ui, ("unsaved", title), NARROW, content, aside, answers);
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
    let name = name_for_an_agent(folder);
    let (program, folder) = (program.display().to_string(), folder.display().to_string());
    // Claude Code refuses a name that it knows already, even for the new file of a program that was updated.
    let commands = format!("claude mcp remove {name}\nclaude mcp add {name} -- \"{program}\" mcp \"{folder}\"");
    let settings = format!(
        "{{\n  \"mcpServers\": {{\n    \"{name}\": {{\n      \"command\": {},\n      \"args\": [\"mcp\", {}]\n    }}\n  }}\n}}",
        quoted(&program),
        quoted(&folder)
    );
    let content = |ui: &mut Ui| {
        ui.set_width(ui.available_width());
        ui.add(Label::new(theme::body(t.agent_help())).wrap());
        let help = Some(t.for_claude_code_help());
        for (name, text, help) in [(t.for_claude_code(), &commands, help), (t.for_other_agents(), &settings, None)] {
            ui.add_space(6.0);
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
            if let Some(help) = help {
                ui.add(Label::new(theme::small(help)).wrap());
            }
        }
        None
    };
    dialog(ui, ("agent", t.agent_title()), WIDE, content, |_| {}, (Button::new(t.close()), None)).is_none()
}

/// What the friends of the translator see on Discord, and whether they see it.
fn show_discord(ui: &Ui, t: Language, studio: &Studio, is_shown: bool, actions: &mut Vec<Action>) -> bool {
    let Activity { place, progress, buttons } = studio.activity(t);
    let content = |ui: &mut Ui| {
        ui.set_width(ui.available_width());
        ui.add(Label::new(theme::body(t.discord_help())).wrap());
        ui.add_space(4.0);
        if widgets::switch(ui, true, t.show_on_discord(), is_shown).clicked() {
            actions.push(Action::ShowOnDiscord(!is_shown));
        }
        if !is_shown {
            return None;
        }
        ui.add_space(6.0);
        ui.add(Label::new(theme::strong(t.on_discord())).wrap());
        let background = ui.painter().add(Shape::Noop);
        let shown = Frame::new().inner_margin(vec2(12.0, 9.0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.add(Label::new(theme::strong(discord::TITLE)).wrap());
            for line in [place, progress, buttons.map(|(label, _)| label).join(" · ")] {
                ui.add(Label::new(theme::small(line)).wrap());
            }
        });
        ui.painter().set(background, Shape::rect_filled(shown.response.rect, theme::RADIUS, theme::WALL_TOP));
        None
    };
    dialog(ui, ("discord", t.discord_title()), NARROW, content, |_| {}, (Button::new(t.close()), None)).is_none()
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
        } else {
            // For the outline of the switch.
            ui.add_space(4.0);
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
    let answer = dialog(ui, ("about", &title), NARROW, content, aside, (Button::new(t.close()), main));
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
            Work::Program => (in_paragraphs(include_str!("../../../LICENSE")), works[0].1),
            Work::Fonts => (in_paragraphs(include_str!("../assets/fonts/LICENSE.txt")), works[1].1),
            // From `scripts/licenses.py`, which writes each paragraph on one line.
            Work::Libraries => (include_str!("../assets/licenses.txt").to_owned(), works[2].1),
        };
        let height = widgets::room_in_a_dialog(ui) - (ui.cursor().top() - top);
        Some(widgets::long_text(ui, name, with_titles(&text), height.clamp(90.0, 380.0)))
    };
    let answer = dialog(ui, ("licenses", t.licenses()), WIDE, content, |_| {}, (Button::back(t.back()), None));
    *view = answer.is_none().then(|| chosen.unwrap_or(work));
    true
}

/// What is before the titles that are in the middle of the line.
const MIDDLE: &str = "            ";

/// A license whose lines end with the paragraphs, for the window to cut them where it ends.
fn in_paragraphs(text: &str) -> String {
    /// Before this length, a line ends where its author wanted.
    const SHORT: usize = 40;
    let is_a_title = |line: &str| line.starts_with("# ") || line.starts_with(MIDDLE);
    // Whose work it is has a line of its own.
    let is_a_sentence = |line: &str| line.contains(char::is_alphabetic) && !line.starts_with("Copyright");
    let (mut paragraphs, mut last) = (String::with_capacity(text.len()), "");
    for line in text.lines() {
        let words = if is_a_title(line) { line } else { line.trim() };
        let goes_on = last.len() >= SHORT && !is_a_title(line) && [last, words].into_iter().all(is_a_sentence);
        if !paragraphs.is_empty() {
            paragraphs.push(if goes_on { ' ' } else { '\n' });
        }
        paragraphs.push_str(words);
        last = if is_a_title(line) { "" } else { words };
    }
    paragraphs
}

/// A license, whose titles start with `# ` or are in the middle of the line.
fn with_titles(text: &str) -> LayoutJob {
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

/// The studio of each draft has a name of its own for an agent. Claude Code only takes these letters in a name.
fn name_for_an_agent(folder: &Path) -> String {
    let name = folder.file_name().unwrap_or_default().to_string_lossy();
    let words = name.split(|letter: char| !letter.is_ascii_alphanumeric() && letter != '_');
    let words: Vec<_> = words.filter(|word| !word.is_empty()).collect();
    if words.is_empty() { "steins-gate".to_owned() } else { words.join("-") }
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
    fn an_agent_can_have_several_drafts() {
        for (folder, name) in [
            ("/drafts/steins-gate-fr", "steins-gate-fr"),
            ("/drafts/steins-gate-pt-br-2", "steins-gate-pt-br-2"),
            ("/home/me/Ma traduction (relue)/", "Ma-traduction-relue"),
            ("/home/me/翻訳", "steins-gate"),
            ("/", "steins-gate"),
        ] {
            assert_eq!(name_for_an_agent(Path::new(folder)), name, "{folder}");
        }
    }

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
        let mut form = Form::of(&form.info().unwrap());
        assert_eq!(form.info(), Some(form.opened.clone()));
        // What is needed is saved as it was while there is nothing in its place.
        form.version.clear();
        form.language = "?".into();
        form.website = " example.org".into();
        assert_eq!(form.missing(), Some(Needed::Language));
        let saved = form.to_save();
        assert_eq!([&saved.version, &saved.language], ["0.1", "pt-BR"]);
        assert_eq!(saved.website.as_deref(), Some("https://example.org"));
    }

    #[test]
    fn a_language_is_a_code() {
        for code in ["fr", "fil", "pt-BR", "pt_BR", "zh-Hant", "sr-Latn-RS", "es-419"] {
            assert!(is_a_language(code), "{code}");
        }
        for name in ["", "f", "French", "allemand", "fr-", "-fr", "français", "fr BR", "12"] {
            assert!(!is_a_language(name), "{name}");
        }
        // The players of a translation that already has another one still get its next versions.
        let info = Info { name: "Test".into(), language: "French".into(), version: "1.0".into(), ..Info::default() };
        let mut form = Form::of(&info);
        assert_eq!(form.info(), Some(info));
        form.language = "Spanish".into();
        assert_eq!((form.missing(), form.to_save().language.as_str()), (Some(Needed::Language), "French"));
    }

    #[test]
    fn a_license_keeps_all_its_words() {
        for text in [include_str!("../../../LICENSE"), include_str!("../assets/fonts/LICENSE.txt")] {
            let paragraphs = in_paragraphs(text);
            assert!(paragraphs.split_whitespace().eq(text.split_whitespace()));
            assert_eq!(paragraphs.matches("\n\n").count(), text.matches("\n\n").count());
        }
        let license = in_paragraphs(include_str!("../../../LICENSE"));
        assert!(
            license.contains("\nCopyright (C) 2007 Free Software Foundation, Inc. <https://fsf.org/>\nEveryone is ")
        );
        assert!(license.contains("When we speak of free software, we are referring to freedom, not price."));
        let fonts = in_paragraphs(include_str!("../assets/fonts/LICENSE.txt"));
        assert!(
            fonts.contains(
                "\nPREAMBLE\nThe goals of the Open Font License (OFL) are to stimulate worldwide development"
            )
        );
    }

    #[test]
    fn paths_of_windows_fit_in_json() {
        assert_eq!(quoted(r#"C:\Games\"S;G""#), r#""C:\\Games\\\"S;G\"""#);
    }
}
