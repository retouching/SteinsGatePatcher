//! Puts together what the game shows outside of its scenes, with the texts of the translation.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use super::{Place, Project};
use crate::captions::{self, Words};
use crate::catalog::{BOARDS, Catalog, MAILS, Section, StringId, TIPS, Target};
use crate::charset::{Alphabet, Style};
use crate::error::Result;
use crate::image::Area;
use crate::launcher::{self, LAUNCHER_ZOOM, LauncherPage, LauncherWords, launcher_word};
use crate::letters::Letters;
use crate::markup::Piece;
use crate::menus::{self, Item, Layout, Look, MenuKind, Run};
use crate::scene::{self, Shot};
use crate::screen::{Layer, Preview, Shown};
use crate::texts;

/// A menu of the game, its mails, its glossary or a page of its message boards.
#[derive(Debug)]
pub struct Menu {
    pub kind: MenuKind,
    pub section: Section,
    /// What it shows, in the order that it is read.
    pub texts: Vec<Place>,
    screens: Vec<Screen>,
}

/// A screen of a menu, and all the texts that belong to it.
#[derive(Debug)]
struct Screen {
    view: View,
    texts: Vec<Place>,
}

#[derive(Debug)]
enum View {
    Layout(Layout),
    /// Number of a mail.
    Mail(usize),
    /// A word of the glossary, and one of its pages.
    Word(usize, usize),
    /// A page of the message boards, and one of its paragraphs.
    Page(usize, usize),
    /// The launcher as it is when it shows a text.
    Launcher(&'static str),
}

/// Where a text shows, in pixels of the picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spot {
    pub place: Place,
    /// Left, top, right and bottom.
    pub area: [i32; 4],
}

/// The menus, and the text that each string or word of a picture is.
#[derive(Default)]
pub(crate) struct Menus {
    pub list: Vec<Menu>,
    strings: HashMap<StringId, Place>,
    pub words: HashMap<captions::Id, Place>,
    /// The texts of the launcher, by their names.
    launcher: BTreeMap<&'static str, Place>,
    /// The first menu that has each text, and its first screen that shows it.
    homes: HashMap<Place, (usize, Option<usize>)>,
}

/// Letters to write, and the text that they are if someone translates it.
type Written = (Option<Place>, Vec<Piece>, Style);

impl Menu {
    /// Number of its screens.
    pub fn screens(&self) -> usize {
        self.screens.len()
    }

    /// The screen that shows a text: the given one if it does, or the first one.
    pub fn screen_with(&self, text: Place, screen: usize) -> Option<usize> {
        let has_it = |&screen: &usize| self.screens.get(screen).is_some_and(|screen| screen.texts.contains(&text));
        std::iter::once(screen).chain(0..self.screens.len()).find(has_it)
    }

    /// The texts of one of its screens.
    pub fn texts_of(&self, screen: usize) -> &[Place] {
        &self.screens[screen].texts
    }
}

impl Menus {
    pub fn new(catalog: &Catalog) -> Self {
        let mut menus = Self::default();
        let files = || catalog.files.iter().enumerate().filter(|(_, file)| file.section != Section::Story);
        for (file, texts) in files() {
            for (line, unit) in texts.units().enumerate() {
                let place = Place { file, line };
                menus.strings.extend(unit.target.strings().map(|id| (id, place)));
                match unit.target {
                    Target::Lines(lines) => _ = menus.strings.insert(lines.first, place),
                    Target::Words(ids) => menus.words.extend(ids.iter().map(|&id| (id, place))),
                    Target::Launcher(key) => _ = menus.launcher.insert(key, place),
                    Target::Strings(..) | Target::Title { .. } | Target::Speaker(..) | Target::Nowhere => {}
                }
            }
        }
        menus.add_mails(catalog);
        menus.add_words(catalog);
        for group in menus::groups(catalog.edition) {
            let screens = group.screens.into_iter().map(|layout| {
                let texts = menus.texts_of(catalog, &layout);
                Screen { view: View::Layout(layout), texts }
            });
            let screens = screens.filter(|screen| !screen.texts.is_empty()).collect();
            menus.add(group.kind, group.section, screens);
        }
        menus.add_pages(catalog);
        for (kind, pages) in launcher::pages() {
            let screens = pages.into_iter().map(|(key, texts)| {
                let texts = texts.iter().filter_map(|key| menus.launcher.get(key)).copied().collect();
                Screen { view: View::Launcher(key), texts }
            });
            menus.add(kind, Section::Launcher, screens.collect());
        }

        let known: HashSet<Place> = menus.list.iter().flat_map(|menu| &menu.texts).copied().collect();
        for (file, texts) in files() {
            let others = (0..texts.len()).map(|line| Place { file, line }).filter(|place| !known.contains(place));
            let others: Vec<_> = others.collect();
            if others.is_empty() {
                continue;
            }
            match menus.list.iter_mut().find(|menu| menu.kind == MenuKind::Others && menu.section == texts.section) {
                Some(menu) => menu.texts.extend(others),
                None => {
                    let (section, screens) = (texts.section, Vec::new());
                    menus.list.push(Menu { kind: MenuKind::Others, section, texts: others, screens });
                }
            }
        }
        for (number, menu) in menus.list.iter().enumerate() {
            for (screen, shown) in menu.screens.iter().enumerate() {
                for &text in &shown.texts {
                    menus.homes.entry(text).or_insert((number, Some(screen)));
                }
            }
            for &text in &menu.texts {
                menus.homes.entry(text).or_insert((number, None));
            }
        }
        menus
    }

    fn add(&mut self, kind: MenuKind, section: Section, screens: Vec<Screen>) {
        let mut known = HashSet::new();
        let all = screens.iter().flat_map(|screen| &screen.texts).copied();
        let texts: Vec<_> = all.filter(|&place| known.insert(place)).collect();
        if !texts.is_empty() {
            self.list.push(Menu { kind, section, texts, screens });
        }
    }

    fn add_mails(&mut self, catalog: &Catalog) {
        let Some(script) = catalog.script(MAILS) else { return };
        let mut known = HashSet::new();
        let screens = catalog.mails.iter().enumerate().filter_map(|(number, mail)| {
            let strings = [mail.contact, mail.subject, mail.text].map(|index| StringId::new(script, index));
            let texts: Vec<_> = strings.iter().filter_map(|id| self.strings.get(id)).copied().collect();
            // The game also has each step of a mail that is being written.
            let before = known.len();
            known.extend(texts.iter().copied());
            (known.len() > before).then_some(Screen { view: View::Mail(number), texts })
        });
        let screens = screens.collect();
        self.add(MenuKind::Mails, Section::Phone, screens);
    }

    fn add_words(&mut self, catalog: &Catalog) {
        let Some(script) = catalog.script(TIPS) else { return };
        let screens = catalog.words.iter().enumerate().flat_map(|(number, word)| {
            let strings = &self.strings;
            word.pages.iter().enumerate().map(move |(page, &text)| {
                let shown = [Some(word.category), Some(word.title), word.reading, Some(text)];
                let ids = shown.into_iter().flatten().map(|index| StringId::new(script, index));
                let texts = ids.filter_map(|id| strings.get(&id)).copied().collect();
                Screen { view: View::Word(number, page), texts }
            })
        });
        let screens = screens.collect();
        self.add(MenuKind::Words, Section::Tips, screens);
    }

    fn add_pages(&mut self, catalog: &Catalog) {
        let Some(script) = catalog.script(BOARDS) else { return };
        for (number, page) in catalog.pages.iter().enumerate() {
            let screens = page.paragraphs.iter().enumerate().map(|(paragraph, text)| {
                let place = self.strings.get(&StringId::new(script, text.string));
                Screen { view: View::Page(number, paragraph), texts: place.copied().into_iter().collect() }
            });
            let screens = screens.collect();
            self.add(MenuKind::Page(number + 1), Section::Boards, screens);
        }
    }

    /// The texts of a screen.
    fn texts_of(&self, catalog: &Catalog, layout: &Layout) -> Vec<Place> {
        let mut places = Vec::new();
        for item in &layout.show {
            match item {
                Item::Piece { of, from, .. } => {
                    places.extend(words_in(&catalog.pictures, of, *from).filter_map(|(id, _)| self.words.get(&id)));
                }
                Item::Text { runs, .. } => places.extend(runs.iter().filter_map(|run| {
                    let Run::String { script, index } = run else { return None };
                    self.strings.get(&StringId::new(catalog.script(script)?, *index))
                })),
                Item::Fill(..) => {}
            }
        }
        places
    }

    /// The first menu that shows a text, and its screen.
    pub fn screen_of(&self, text: Place) -> Option<(usize, usize)> {
        let &(menu, screen) = self.homes.get(&text)?;
        Some((menu, screen?))
    }

    /// The section of the first menu that has a text. Those of the story have none.
    pub fn section_of(&self, text: Place) -> Option<Section> {
        self.homes.get(&text).map(|&(menu, _)| self.list[menu].section)
    }
}

/// The words of a picture that are in a part of it.
fn words_in(
    pictures: &captions::Pictures,
    picture: &str,
    part: Area,
) -> impl Iterator<Item = (captions::Id, &'static Words)> {
    let words = pictures
        .numbered(picture)
        .into_iter()
        .flat_map(|(number, known)| known.words.iter().enumerate().map(move |(at, words)| ((number, at), words)));
    words.filter(move |(_, words)| words.is_in(part))
}

/// A screen under construction.
struct Assembly<'a> {
    letters: &'a Letters,
    layers: Vec<Layer>,
    spots: Vec<(Place, Area)>,
}

impl Assembly<'_> {
    fn write(&mut self, texts: Vec<Written>, look: &Look, at: (i32, i32), room: u32) {
        let (places, texts): (Vec<_>, Vec<_>) =
            texts.into_iter().map(|(place, text, style)| (place, (text, style))).unzip();
        let (text, areas) = self.letters.label(&texts, look, at, room);
        self.spots.extend(places.into_iter().zip(areas).filter_map(|(place, area)| place.zip(area)));
        self.layers.push(Layer::Text(text));
    }

    fn finish(self, layout: &Layout) -> Preview {
        // What is covered cannot be pointed at.
        let shown = self.spots.into_iter().map(|(place, area)| (place, area.shared(layout.window)));
        let spots = shown.filter(|(_, area)| area.width() > 0 && area.height() > 0);
        let spots = spots.map(|(place, area)| Spot { place, area: area.into() }).collect();
        Preview::of_screen(layout.size, self.layers, spots)
    }
}

impl Project {
    /// What the game shows outside of the story: its menus, its mails, its glossary, its message boards.
    pub fn menus(&self) -> &[Menu] {
        &self.menus.list
    }

    /// The first menu that shows a text, and its screen.
    pub fn screen_of(&self, text: Place) -> Option<(usize, usize)> {
        self.menus.screen_of(text)
    }

    /// The first menu that has a text. Nothing for those of the story.
    pub fn menu_of(&self, text: Place) -> Option<usize> {
        self.menus.homes.get(&text).map(|&(menu, _)| menu)
    }

    /// The section where the game shows a text. The words of the pictures and the texts of the interface are
    /// where their screen is.
    pub fn section_of(&self, text: Place) -> Section {
        self.menus.section_of(text).unwrap_or(self.documents[text.file].section)
    }

    /// A screen of a menu.
    pub fn preview_of_menu(&mut self, menu: usize, screen: usize, is_translated: bool) -> Result<Preview> {
        let made = match self.menus.list[menu].screens[screen].view {
            View::Launcher(key) => return self.preview_of_launcher(key, is_translated),
            View::Layout(_) => None,
            View::Mail(number) => Some(self.mail(number)),
            View::Word(word, page) => Some(menus::word(self.catalog.edition, &self.catalog.words, word, page)),
            View::Page(page, paragraph) => Some(menus::page(&self.catalog.pages[page], paragraph)),
        };
        let scene = match &self.menus.list[menu].screens[screen].view {
            View::Layout(layout) => layout.scene,
            _ => None,
        };
        let shot = scene.and_then(|(script, index)| self.shot_at(self.catalog.script(script)?, index).cloned());
        let layout = match &self.menus.list[menu].screens[screen].view {
            View::Layout(layout) => layout,
            _ => made.as_ref().expect("the other screens were just made"),
        };
        Ok(self.compose(layout, shot, is_translated))
    }

    /// The window of the launcher when it shows a text.
    fn preview_of_launcher(&self, key: &'static str, is_translated: bool) -> Result<Preview> {
        let Some(painter) = &self.painter else {
            return Ok(Preview::of_page(self.draw(self.menus.launcher[key], is_translated)?));
        };
        let texts = self
            .menus
            .launcher
            .iter()
            .filter(|_| is_translated)
            .map(|(&key, &place)| (key.to_owned(), texts::for_the_launcher(&self.line(place).translation)));
        let mut words = LauncherWords::new(&self.info, texts.collect());
        if words.authors().is_none() {
            // The window then says nothing: the translator still has to see where they go.
            words.authors = launcher_word("translated_by").map(str::to_owned).into_iter().collect();
        }
        let font = words.font_among(&self.others.fonts).map(|path| self.folder.join(path));
        let page = LauncherPage { key, edition: self.catalog.edition, words: Arc::new(words), font };
        let spots = painter.texts(&page).into_iter().filter_map(|(key, area)| {
            let area = area.map(|side| (side * LAUNCHER_ZOOM as f32).round() as i32);
            Some(Spot { place: *self.menus.launcher.get(key)?, area })
        });
        let spots = spots.collect();
        Ok(Preview::of_launcher(painter.clone(), page, spots))
    }

    /// What the screen shows behind a string of a script.
    pub(super) fn shot_at(&mut self, script: usize, index: usize) -> Option<&Shot> {
        self.shots.entry(script).or_insert_with(|| scene::read(&self.catalog.scripts[script])).get(&index)
    }

    /// A mail, as high as its longest version: it does not change when the translator goes from one to the other.
    fn mail(&self, number: usize) -> Layout {
        let mail = &self.catalog.mails[number];
        let (look, width) = menus::MAIL;
        let lines = [false, true].map(|is_translated| {
            let text = self.string(MAILS, mail.text, is_translated);
            text.map_or(0, |(_, text, style)| self.letters.lines(&text, style, look.room(width)))
        });
        menus::mail(mail, lines[0].max(lines[1]))
    }

    /// A picture as `preview_of` shows it, with the place of its words for those who point at them.
    pub fn preview_to_point_at(&self, picture: &str, is_translated: bool) -> Preview {
        let shown = self.shown(picture, is_translated);
        let (width, height) = self.catalog.pictures.numbered(picture).map_or((0, 0), |(_, table)| table.size);
        let words = self.words_shown(&shown, Area::sized(0, 0, width as i32, height as i32));
        let spots = words.filter_map(|(_, place, area)| Some(Spot { place: place?, area: area.into() })).collect();
        Preview::of_picture(shown, spots)
    }

    /// The words of a part of a picture, the text that each one is, and where it shows: a translation is not as wide
    /// as the original. Those of a picture that the table does not have may be anywhere.
    fn words_shown(&self, shown: &Shown, part: Area) -> impl Iterator<Item = (&'static Words, Option<Place>, Area)> {
        let is_known = |picture| shown.own.is_none() && !self.catalog.pictures.is_other(picture);
        words_in(&self.catalog.pictures, &shown.name, part).filter(move |&((picture, _), _)| is_known(picture)).map(
            |(id, words)| {
                let text = shown.words.get(&id.1);
                let area = text.map_or(words.at, |text| captions::area(id, text, &shown.fonts));
                (words, self.menus.words.get(&id).copied(), area)
            },
        )
    }

    fn compose(&self, layout: &Layout, shot: Option<Shot>, is_translated: bool) -> Preview {
        let layers = Vec::from_iter(shot.map(Layer::Scene));
        let mut assembly = Assembly { letters: &self.letters, layers, spots: Vec::new() };
        // Most menus take many pieces from the same picture.
        let mut pictures = HashMap::<_, Shown>::new();
        for item in &layout.show {
            match item {
                Item::Piece { of, from, to } => {
                    let shown = pictures.entry(of).or_insert_with(|| self.shown(of, is_translated)).clone();
                    let (right, down) = (to.0 - from.0, to.1 - from.1);
                    let mut part = *from;
                    for (words, place, area) in self.words_shown(&shown, *from) {
                        // Translated words can need more room than the official ones.
                        part = part.with(words.room);
                        assembly.spots.extend(place.map(|place| (place, area.moved(right, down))));
                    }
                    assembly.layers.push(Layer::Piece { shown, from: part, to: (part.0 + right, part.1 + down) });
                }
                Item::Fill(color, area) => assembly.layers.push(Layer::Fill(*color, *area)),
                Item::Text { runs, look, to, room } => {
                    let texts = runs.iter().filter_map(|run| match run {
                        Run::Plain(text) => Some((None, plain(text), Style::Proportional)),
                        Run::String { script, index } => self.string(script, *index, is_translated),
                        Run::Example { script, index } => {
                            let (_, text, style) = self.string(script, *index, is_translated)?;
                            Some((None, text, style))
                        }
                    });
                    assembly.write(texts.collect(), look, *to, *room);
                }
            }
        }
        assembly.finish(layout)
    }

    /// A string of a script, or its translation. Nothing if the script does not have it.
    fn string(&self, script: &str, index: usize, is_translated: bool) -> Option<Written> {
        let script = self.catalog.script(script).filter(|&script| index < self.catalog.scripts[script].len())?;
        let id = StringId::new(script, index);
        let message = self.catalog.message(id).ok()?;
        let place = self.menus.strings.get(&id).copied();
        let pieces =
            place.map_or_else(|| plain(&message.text()), |place| self.pieces(place, message.alphabet, is_translated));
        Some((place, pieces, message.alphabet.style))
    }

    /// The letters of a text, or of its translation. While a tag is being written, it is shown as it is.
    fn pieces(&self, place: Place, alphabet: Alphabet, is_translated: bool) -> Vec<Piece> {
        let (unit, line) = (self.unit(place), self.line(place));
        let text = if is_translated && !line.translation.is_empty() { &line.translation } else { unit.source };
        texts::read(&unit, text, alphabet).unwrap_or_else(|_| plain(text))
    }
}

/// A text without any tag.
pub(super) fn plain(text: &str) -> Vec<Piece> {
    text.chars().map(|c| if c == '\n' { Piece::NewLine } else { Piece::Char(c) }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{Page, Paragraph};
    use crate::progress::Progress;
    use crate::screen::Screen as Drawing;
    use crate::testing::{self, Folder};

    fn project(folder: &Folder) -> Project {
        let game = testing::game_with_a_phone(folder);
        testing::translation(folder, "fr", "");
        Project::open(&game, &folder.path.join("fr"), &Progress::default()).unwrap()
    }

    /// The text of the first place that has it.
    fn find(project: &Project, text: &str) -> Place {
        project.search(text).into_iter().find(|&place| project.original(place).text == text).unwrap()
    }

    fn texts<'a>(project: &'a Project, places: &[Place]) -> Vec<&'a str> {
        places.iter().map(|&place| project.original(place).text).collect()
    }

    #[test]
    fn every_text_is_on_the_screen_that_shows_it() {
        let folder = Folder::temporary();
        let project = project(&folder);
        let of = |kind| project.menus().iter().find(|menu| menu.kind == kind).unwrap();
        assert_eq!(
            texts(&project, &of(MenuKind::Mails).texts),
            ["Daru", "Trouble", "Where are you?", "Mayuri", "Tutturu!"]
        );
        let words = ["Science", "IBN 5100", "An old computer.", "SERN", "They {tip}know{/tip}."];
        assert_eq!(texts(&project, &of(MenuKind::Words).texts), words);
        let board = of(MenuKind::Page(1));
        assert_eq!((board.section, board.screens()), (Section::Boards, 3));
        assert_eq!(texts(&project, &of(MenuKind::Phone).texts), ["Open Mailbox"]);
        // Those of the picture that lists the keys come after it.
        assert_eq!(texts(&project, &of(MenuKind::Glossary).texts)[0], "No Data");

        // The words of a picture that is in no menu are together, with no screen.
        let other = of(MenuKind::Others);
        assert_eq!((texts(&project, &other.texts), other.screens()), (vec!["OPEN", "CLOSED"], 0));
        assert_eq!(project.screen_of(other.texts[0]), None);
        assert_eq!(project.menu_of(Place { file: 0, line: 0 }), None, "a scene");
        // A text of the interface belongs to the screen that shows it.
        let sections = ["Open Mailbox", "No Data", "OPEN", "Daru", "“Me.”"].map(|text| find(&project, text));
        assert_eq!(
            sections.map(|text| project.section_of(text)),
            [Section::Phone, Section::Tips, Section::Interface, Section::Phone, Section::Story]
        );

        // The category is on the screen of every word: the current one stays.
        let category = find(&project, "Science");
        assert_eq!(
            [0, 1, 7].map(|screen| of(MenuKind::Words).screen_with(category, screen)),
            [Some(0), Some(1), Some(0)]
        );
        assert_eq!(of(MenuKind::Words).screen_with(find(&project, "SERN"), 0), Some(1));
        assert_eq!(of(MenuKind::Words).screen_with(find(&project, "Daru"), 0), None);
    }

    #[test]
    fn says_where_the_texts_are() {
        let folder = Folder::temporary();
        let mut project = project(&folder);
        let mut drawing = Drawing::new(&project.game.clone());
        let text = find(&project, "Where are you?");
        let (menu, screen) = project.screen_of(text).unwrap();
        let mut spots = |project: &mut Project, is_translated: bool| {
            let preview = project.preview_of_menu(menu, screen, is_translated).unwrap();
            let picture = drawing.draw(&preview, (4000, 4000)).unwrap();
            assert_eq!(Some((picture.width, picture.height)), preview.size());
            preview.spots().to_vec()
        };
        let official = spots(&mut project, true);
        assert_eq!(
            texts(&project, &official.iter().map(|spot| spot.place).collect::<Vec<_>>()),
            ["Daru", "Trouble", "Where are you?"]
        );

        // The corner of the frame around one of them.
        let framed = project.preview_of_menu(menu, screen, false).unwrap().pointing_at(text);
        let picture = Drawing::new(&project.game.clone()).draw(&framed, (4000, 4000)).unwrap();
        let [left, top, ..] = official[2].area.map(|side| side as usize - 7);
        assert_eq!(picture.pixels[4 * (top * picture.width + left)..][..4], [255, 160, 60, 255]);

        project.write(text, "Où es-tu passé ? Réponds !", false).unwrap();
        let translated = spots(&mut project, true);
        assert_eq!(translated[..2], official[..2]);
        assert!(translated[2].area[2] > official[2].area[2] + 100);
        assert_eq!(spots(&mut project, false), official);

        // A long mail makes the screen longer, in both languages.
        project.write(text, &"Où es-tu ? ".repeat(80), false).unwrap();
        let sizes = [false, true].map(|is_translated| project.preview(text, is_translated).unwrap().size().unwrap());
        assert!(sizes[0].1 > 606 && sizes[0] == sizes[1]);
    }

    #[test]
    fn a_page_of_the_boards_goes_down_to_the_paragraph() {
        let folder = Folder::temporary();
        let mut project = project(&folder);
        let paragraph = find(&project, "I came from\nthe year 2036.");
        assert_eq!(project.original(paragraph).room.map(|(lines, _)| lines), Some(3));
        let spots = project.preview(paragraph, false).unwrap().spots().to_vec();
        assert_eq!(spots.len(), 3, "the whole page is there");
        let [first, second] = [spots[0].area, spots[1].area];
        assert!(second[0] > first[0], "it is a bit further on the right");
        assert_eq!(second[1] - first[1], 2 * 34);

        let page = |lines: usize| {
            let paragraphs = (0..lines / 4).map(|number| Paragraph {
                string: number,
                line: 4 * number,
                used: 3,
                available: 3,
                indent: 0,
                width: 900,
            });
            Page { lines, is_wide: false, paragraphs: paragraphs.collect() }
        };
        // Top of each paragraph that is written.
        let tops = |chosen: usize| -> Vec<i32> {
            let layout = menus::page(&page(200), chosen);
            let of = |item: &Item| if let Item::Text { to, .. } = item { Some(to.1) } else { None };
            layout.show.iter().filter_map(of).collect()
        };
        let window = menus::page(&page(200), 0).window;
        assert!([0, 20, 49].iter().all(|&chosen| tops(chosen).len() < 7), "only what shows is written");
        assert_eq!(tops(0)[0], spots[0].area[1] + (spots[0].area[3] - spots[0].area[1]) / 2);
        assert!(tops(20).contains(&((window.1 + window.3) / 2 - 34)));
        assert!((window.3 - 5 * 34..window.3).contains(tops(49).last().unwrap()));
    }
}
