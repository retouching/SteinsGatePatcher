//! What someone does with the lines of a video.

use sgp_engine::videos::Time;

use super::Told;
use super::reel::{About, Changed, Reel, Side};
use crate::studio::{Message, Studio};

impl Studio {
    /// Changes the lines of the video that is open. A file that cannot be read keeps its own.
    pub(super) fn change_lines(&mut self, about: About, change: impl FnOnce(&mut Reel)) {
        let videos = &mut self.videos;
        let reel = &mut videos.reels[videos.current];
        if reel.video.broken().is_some() {
            return;
        }
        let changed = reel.change(about, self.now, change);
        if changed == Changed::Nothing {
            return;
        }
        reel.check_again(&self.project, &changed);
        videos.told = None;
        videos.work_on_the_lines();
        if !matches!(about, About::Held(_)) {
            videos.let_go();
        }
        videos.list();
        self.changed = Some(self.now);
    }

    /// Opens a line, or adds it to those that change together.
    pub(super) fn choose_line(&mut self, choose: impl FnOnce(&mut Reel)) {
        let videos = &mut self.videos;
        choose(&mut videos.reels[videos.current]);
        videos.work_on_the_lines();
        (videos.comes, self.is_away) = (true, true);
    }

    /// Goes to the next line, or to the previous one.
    pub(super) fn step_line(&mut self, is_forward: bool) {
        if let Some(next) = self.videos.current().next(is_forward) {
            self.choose_line(|reel| reel.choose(Some(next)));
        }
    }

    /// A new line to write, from a moment or from the image on the screen.
    pub(super) fn add_line(&mut self, from: Option<Time>, to: Option<Time>) {
        let Some(from) = from.or_else(|| Some(self.videos.here()?.1)) else { return };
        self.change_lines(About::Alone, |reel| reel.add(from, to));
        (self.videos.comes, self.videos.wants_text, self.is_away) = (true, true, true);
    }

    pub(super) fn duplicate_line(&mut self) {
        self.change_lines(About::Alone, Reel::duplicate);
        (self.videos.comes, self.is_away) = (true, true);
    }

    /// Cuts the line that is open where the video is.
    pub(super) fn cut_line(&mut self) {
        let at = self.videos.here().map_or_default(|(_, at)| at);
        self.change_lines(About::Alone, |reel| reel.cut(at));
    }

    pub(super) fn remove_lines(&mut self) {
        let mut count = 0;
        self.change_lines(About::Alone, |reel| count = reel.remove());
        if count > 0 {
            self.videos.told = Some((Told::Removed(count), self.now));
            self.is_away = true;
        }
    }

    /// The chosen lines are to review, or they are not any more.
    pub(super) fn review_lines(&mut self) {
        let is_to_review = self.videos.current().current_line().is_some_and(|line| !line.review);
        self.change_lines(About::Alone, |reel| reel.each(|line| line.review = is_to_review));
    }

    pub(super) fn accept_lines(&mut self) {
        self.change_lines(About::Alone, |reel| reel.each(|line| line.review = false));
    }

    /// Undoes the last change of the lines, or does it again.
    pub(super) fn go_through_changes(&mut self, is_back: bool) {
        let videos = &mut self.videos;
        let reel = &mut videos.reels[videos.current];
        match reel.go(is_back) {
            Ok(false) => return,
            Ok(true) => {}
            Err(error) => return self.tell(Message::Failed(error)),
        }
        reel.check(&self.project);
        (videos.told, videos.comes, self.is_away) = (None, true, true);
        videos.let_go();
        videos.list();
        self.changed = Some(self.now);
    }

    /// Lets go of what the mouse holds, which goes back to where it was.
    pub(super) fn take_back(&mut self) {
        let videos = &mut self.videos;
        videos.let_go();
        let reel = &mut videos.reels[videos.current];
        match reel.take_back() {
            Ok(false) => return reel.settle(),
            Ok(true) => {}
            Err(error) => return self.tell(Message::Failed(error)),
        }
        reel.check(&self.project);
        videos.list();
        self.changed = Some(self.now);
    }

    /// The line starts on the image of the screen, or ends with it.
    pub(super) fn set_side_here(&mut self, side: Side) {
        let Some((image, _)) = self.videos.here() else { return };
        self.set_side_on(side, image, About::Alone);
    }

    /// The same for any image of the video.
    pub(super) fn set_side_on(&mut self, side: Side, image: u32, about: About) {
        let Some(facts) = self.videos.current().facts else { return };
        // A line shows up to the end of its last image.
        let image = if side == Side::End { image + 1 } else { image };
        self.change_lines(about, |reel| reel.set_side(side, Time::of_image(image, facts.rate)));
    }

    /// Plays the line that is open, alone.
    pub(super) fn play_line(&mut self) {
        let videos = &mut self.videos;
        let line = videos.reels[videos.current].current_line();
        if let (Some(booth), Some(line)) = (&mut videos.booth, line) {
            booth.play_line(line);
        }
    }

    /// Someone marks a line as they hear it, from when the key goes down to when it goes up.
    pub(super) fn mark_line(&mut self, is_down: bool) {
        /// A key that was only touched marks nothing, in seconds.
        const LEAST: f64 = 0.1;
        match (is_down, self.videos.marked) {
            (true, None) => self.videos.marked = self.videos.here().map(|(_, at)| at),
            (false, Some(from)) => {
                self.videos.marked = None;
                let Some((_, to)) = self.videos.here() else { return };
                if to.seconds() > from.seconds() + LEAST {
                    self.change_lines(About::Alone, |reel| reel.add(from, Some(to)));
                    self.is_away = true;
                }
            }
            _ => {}
        }
    }
}
