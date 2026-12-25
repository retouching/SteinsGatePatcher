//! The pictures of the game, and those that take their place.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use eframe::egui::{Context, TextureHandle, TextureOptions};
use sgp_engine::{Picture, Place, Project, Result};

use super::viewer::Lit;
use super::{Progress, can_come_back, progress};
use crate::language::Language;

/// The pictures of the menus, then those of the scenes.
const ARCHIVES: [&str; 3] = ["system", "manual", "bg"];
/// The characters are made of pieces, and the transitions are shapes: only those that are replaced are listed.
const OTHERS: [&str; 2] = ["chara", "mask"];
/// Thumbnails that can be in memory at once, and how many stay before and after those in view. The game has more than
/// 700 pictures.
const MOST_THUMBNAILS: usize = 120;
const AROUND: usize = 40;

/// The pictures to list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    WithWords,
    Replaced,
    All,
}

enum Thumbnail {
    Drawn(TextureHandle),
    /// The picture cannot be drawn. Whether it may be a little later.
    Missing(bool),
}

pub struct Gallery {
    /// Read when the list is first opened.
    pictures: Vec<Picture>,
    /// All those that were replaced since. They stay in the list, to be replaced again.
    replaced: HashSet<String>,
    pub wanted: Wanted,
    /// Part of the names to list.
    pub search: String,
    /// The pictures of the list, and those of them that are in view.
    pub rows: Vec<usize>,
    pub shown: Range<usize>,
    selected: usize,
    /// The words of the selected picture that someone translates, and whether the keyboard has to go there.
    pub word: Option<Place>,
    pub is_word_waiting: bool,
    thumbnails: HashMap<String, Thumbnail>,
    /// Those to draw again, and whether they were asked for since they changed. The old ones stay until then.
    stale: HashMap<String, bool>,
    /// The texts of the pictures that were listed. The game has them in the same place all along.
    words: HashMap<String, Vec<Place>>,
    /// The sizes of the pictures that were selected, unless the game could not give them.
    sizes: HashMap<String, Option<(usize, usize)>>,
}

impl Default for Gallery {
    fn default() -> Self {
        Self {
            pictures: Vec::new(),
            replaced: HashSet::new(),
            wanted: Wanted::WithWords,
            search: String::new(),
            rows: Vec::new(),
            shown: 0..0,
            selected: 0,
            word: None,
            is_word_waiting: false,
            thumbnails: HashMap::new(),
            stale: HashMap::new(),
            words: HashMap::new(),
            sizes: HashMap::new(),
        }
    }
}

impl Gallery {
    /// Reads the pictures, the first time.
    pub fn open(&mut self, project: &Project) -> Result<()> {
        if self.pictures.is_empty() {
            self.read(project)?;
            self.selected = self.rows.first().copied().unwrap_or(0);
        }
        Ok(())
    }

    fn read(&mut self, project: &Project) -> Result<()> {
        // The list keeps the pictures it has if the game cannot be read.
        let mut pictures = Vec::new();
        for archive in ARCHIVES {
            pictures.extend(project.pictures(archive)?);
        }
        for archive in OTHERS {
            let is_listed = |picture: &Picture| picture.own.is_some() || self.replaced.contains(&picture.name);
            pictures.extend(project.pictures(archive)?.into_iter().filter(is_listed));
        }
        let replaced = pictures.iter().filter(|picture| picture.own.is_some());
        self.replaced.extend(replaced.map(|picture| picture.name.clone()));
        // The numbers change when a file comes or leaves. The selected picture stays the same one.
        let selected = self.pictures.get(self.selected).map(|picture| &picture.name);
        let place = selected.and_then(|name| pictures.iter().position(|picture| picture.name == *name));
        self.selected = place.unwrap_or(0);
        self.pictures = pictures;
        self.list();
        Ok(())
    }

    /// Reads the pictures again: other ones may have taken their place, and their words may have changed.
    pub fn renew(&mut self, project: &Project) -> Result<()> {
        if self.pictures.is_empty() {
            return Ok(());
        }
        let changing: Vec<_> = self.pictures.iter().filter(|picture| can_change(picture)).cloned().collect();
        self.read(project)?;
        let has_changed = changing.iter().chain(self.pictures.iter().filter(|picture| can_change(picture)));
        for picture in has_changed {
            self.stale.insert(picture.name.clone(), false);
        }
        Ok(())
    }

    pub fn list(&mut self) {
        let search = self.search.trim().to_lowercase();
        let has_it = |name: &str| name.to_lowercase().contains(&search);
        // The name of its file, or that of its screen in any language: the screens of the game are in English.
        let is_found = |picture: &Picture| {
            let names = Language::ALL.iter().map(|language| language.picture(&picture.name, picture.screen));
            has_it(&picture.name) || names.into_iter().any(|name| has_it(&name))
        };
        let is_wanted = |picture: &Picture| {
            let is_wanted = match self.wanted {
                Wanted::All => true,
                Wanted::WithWords => picture.screen.is_some(),
                Wanted::Replaced => picture.own.is_some(),
            };
            is_wanted && is_found(picture)
        };
        let pictures = self.pictures.iter().enumerate();
        self.rows = pictures.filter(|(_, picture)| is_wanted(picture)).map(|(number, _)| number).collect();
    }

    pub fn picture(&self, number: usize) -> &Picture {
        &self.pictures[number]
    }

    pub fn current(&self) -> Option<&Picture> {
        self.pictures.get(self.selected)
    }

    /// Width and height of the selected picture, which are read the first time.
    pub fn size(&mut self, project: &Project) -> Option<(usize, usize)> {
        let name = &self.pictures.get(self.selected)?.name;
        *self.sizes.entry(name.clone()).or_insert_with(|| project.size_of(name).ok())
    }

    pub fn is_selected(&self, number: usize) -> bool {
        self.selected == number
    }

    pub fn select(&mut self, number: usize) {
        if number != self.selected {
            (self.selected, self.word) = (number, None);
        }
    }

    pub fn select_named(&mut self, name: &str) {
        let number = self.pictures.iter().position(|picture| picture.name == name);
        self.select(number.unwrap_or(self.selected));
    }

    /// Goes to the next picture of the list, or to the previous one.
    pub fn step(&mut self, is_forward: bool) {
        let at = self.rows.iter().position(|&number| number == self.selected);
        let next = match at {
            Some(at) if is_forward => at + 1,
            Some(at) => at.wrapping_sub(1),
            None => 0,
        };
        self.select(self.rows.get(next).copied().unwrap_or(self.selected));
    }

    /// The texts of a picture.
    pub fn words(&mut self, project: &Project, number: usize) -> &[Place] {
        let name = &self.pictures[number].name;
        if !self.words.contains_key(name) {
            self.words.insert(name.clone(), project.words_in(name));
        }
        &self.words[name]
    }

    /// Those that someone can write under the selected picture. The picture of a translation has its own.
    pub fn words_to_write(&mut self, project: &Project) -> &[Place] {
        let is_there = self.current().is_some_and(|picture| !picture.is_replaced());
        if is_there { self.words(project, self.selected) } else { &[] }
    }

    /// How many texts a picture has. If their file can be read, how many of them the game takes, and what is left to
    /// look at.
    pub fn count(&mut self, project: &Project, number: usize) -> (usize, Option<(usize, Progress)>) {
        let places = self.words(project, number);
        let is_readable = places.first().is_none_or(|place| project.documents()[place.file].error.is_none());
        let done = || places.iter().filter(|&&place| project.line(place).is_done()).count();
        (places.len(), is_readable.then(|| (done(), progress(project, places.iter().copied()))))
    }

    /// The thumbnail of a picture, once it is drawn.
    pub fn thumbnail(&self, name: &str) -> Option<&TextureHandle> {
        if let Some(Thumbnail::Drawn(texture)) = self.thumbnails.get(name) { Some(texture) } else { None }
    }

    /// Whether a thumbnail has to be drawn, for the first time or again.
    pub fn needs_thumbnail(&self, name: &str) -> bool {
        self.stale.contains_key(name) || !self.thumbnails.contains_key(name)
    }

    /// A picture has changed. Its thumbnail stays until the new one comes.
    pub fn has_changed(&mut self, name: &str) {
        self.stale.insert(name.to_owned(), false);
    }

    /// Whether something could not be drawn, and may be a little later.
    pub fn can_try_again(&self) -> bool {
        self.failed().next().is_some()
    }

    fn failed(&self) -> impl Iterator<Item = &String> {
        let failed = self.thumbnails.iter().filter(|(_, thumbnail)| matches!(thumbnail, Thumbnail::Missing(true)));
        failed.map(|(name, _)| name)
    }

    /// The game may be back: what could not be drawn is drawn again.
    pub fn try_again(&mut self) {
        let failed: Vec<_> = self.failed().map(|name| (name.clone(), false)).collect();
        self.stale.extend(failed);
        self.sizes.retain(|_, size| size.is_some());
    }

    /// The thumbnails leave the memory. They are drawn again when someone comes back.
    pub fn forget_thumbnails(&mut self) {
        self.thumbnails.clear();
        self.stale.clear();
    }

    /// Its new thumbnail is asked for, with what it shows now.
    pub fn is_asked_for(&mut self, name: &str) {
        self.stale.entry(name.to_owned()).and_modify(|is_asked| *is_asked = true);
    }

    pub fn keep(&mut self, ctx: &Context, name: String, result: Result<Lit>) {
        // What changed since it was asked for is drawn too.
        if self.stale.get(&name) == Some(&true) {
            self.stale.remove(&name);
        }
        let thumbnail = match result {
            Ok(lit) => Thumbnail::Drawn(ctx.load_texture(&name, lit.image, TextureOptions::LINEAR)),
            Err(error) => Thumbnail::Missing(can_come_back(&error)),
        };
        self.thumbnails.insert(name, thumbnail);
        if self.thumbnails.len() > MOST_THUMBNAILS {
            self.forget_those_far_away();
        }
    }

    fn forget_those_far_away(&mut self) {
        let near = self.shown.start.saturating_sub(AROUND)..(self.shown.end + AROUND).min(self.rows.len());
        let near = self.rows.get(near).unwrap_or_default().iter().map(|&number| &*self.pictures[number].name);
        let near: HashSet<_> = near.collect();
        let is_small = |thumbnail: &Thumbnail| matches!(thumbnail, Thumbnail::Missing(_));
        self.thumbnails.retain(|name, thumbnail| is_small(thumbnail) || near.contains(&**name));
    }
}

fn can_change(picture: &Picture) -> bool {
    picture.screen.is_some() || picture.own.is_some()
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Color32, ColorImage};

    use super::*;

    /// Someone who goes through all the pictures of the game does not keep them all in memory.
    #[test]
    fn keeps_the_thumbnails_around_those_in_view() {
        let picture = |number| Picture { name: format!("bg/{number}"), screen: None, own: None, problem: None };
        let pictures: Vec<_> = (0..700).map(picture).collect();
        let mut gallery = Gallery { rows: (0..700).collect(), pictures, ..Gallery::default() };
        let ctx = Context::default();
        for number in 0..700_usize {
            gallery.shown = number.saturating_sub(12)..number + 1;
            let image = ColorImage::filled([2, 1], Color32::BLACK);
            let lit = Lit { image, light: Color32::BLACK, is_page: false, spots: vec![] };
            gallery.keep(&ctx, format!("bg/{number}"), Ok(lit));
            assert!(gallery.thumbnails.len() <= MOST_THUMBNAILS);
            assert!(gallery.shown.clone().all(|number| gallery.thumbnail(&format!("bg/{number}")).is_some()));
        }
        assert!(gallery.thumbnail("bg/0").is_none() && gallery.needs_thumbnail("bg/0"));
    }
}
