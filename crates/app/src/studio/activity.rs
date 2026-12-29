//! What the others can know of the work in the studio. The texts of the game are not in it: someone may be playing.

use sgp_engine::Section;

use super::{Part, Set, Studio};
use crate::discord::Activity;
use crate::language::{self, Language};
use crate::update;

impl Studio {
    pub fn activity(&self, t: Language) -> Activity {
        Activity {
            place: self.place_in_the_game(t),
            progress: format!("{}{} {}", t.progress(), t.colon(), t.percent(self.share())),
            buttons: [(t.go_to_the_repo(), env!("CARGO_PKG_REPOSITORY")), (t.download_the_release(), update::PAGE)],
        }
    }

    /// What is open, and how far it is: `Prologue [SG00_01] (10%)`, `Forums [Page 3] (0%)`, `Options (50%)`.
    fn place_in_the_game(&self, t: Language) -> String {
        // Nobody has to change the pictures and the videos: they have no share.
        let section = match self.part {
            Part::Texts(section) => section,
            Part::Pictures => return t.pictures().to_owned(),
            Part::Videos => return t.videos().to_owned(),
        };
        let (name, progress) = if self.is_choosing {
            (t.section(section).to_owned(), self.progress_of_part(self.part).unwrap_or_default())
        } else {
            let set = self.set_of(self.current);
            (self.name_for_the_others(set, t), self.progress_of(set))
        };
        format!("{name} ({})", t.percent(progress.coverage.share()))
    }

    /// The scenes come after their chapter, and the pages after the forums. The others have a name that is enough.
    fn name_for_the_others(&self, set: Set, t: Language) -> String {
        match set {
            Set::File(file) => {
                let name = t.file(&self.project.documents()[file].name);
                let chapter = self.chapters.iter().find(|chapter| chapter.files.contains(&file));
                match chapter.and_then(|chapter| chapter.folder.as_deref()) {
                    Some(folder) => format!("{} [{name}]", language::chapter(folder)),
                    None => name,
                }
            }
            Set::Menu(menu) => {
                let menu = &self.project.menus()[menu];
                let name = t.menu(menu.kind);
                if menu.section == Section::Boards { format!("{} [{name}]", t.section(menu.section)) } else { name }
            }
        }
    }
}
