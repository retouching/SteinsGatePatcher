//! The pages of the message boards: the narrow ones are read on the phone, the wide ones on a computer.

use super::phone::near;
use super::*;
use crate::catalog::Page;

/// A computer with an empty page in its browser, and the part of it that is shown.
const COMPUTER: &str = "bg/IBG095";
const BROWSER: Area = Area(320, 60, 1580, 769);
/// Height of a line, in pixels.
const LINE: i32 = 34;
const MARGIN: i32 = 11;

/// The part of a page that has a paragraph in its middle.
pub fn page(page: &Page, chosen: usize) -> Layout {
    let (size, letters, paper) = if page.is_wide {
        ((BROWSER.width() as i32, BROWSER.height() as i32), 0.59, Area(16, 171, 1238, BROWSER.height() as i32))
    } else {
        (near::SIZE, 0.58, Area(near::LEFT, near::TOP, near::RIGHT, near::SIZE.1))
    };
    let look = Look::new(letters, BLACK).lines(LINE);
    let shown = paper.height() / LINE as usize;
    let chosen = &page.paragraphs[chosen];
    // Near an end of the page, or if it is too long, the paragraph is not in the middle.
    let first = (chosen.line + chosen.used / 2).saturating_sub(shown / 2).min(chosen.line);
    let first = first.min(page.lines.saturating_sub(shown));

    let top = |width| {
        if page.is_wide {
            piece(COMPUTER, Area(BROWSER.0, BROWSER.1, BROWSER.2, BROWSER.1 + width), (0, 0))
        } else {
            near::bar()
        }
    };
    let mut show = if page.is_wide { vec![top(size.1)] } else { near::body(size.1).collect() };
    show.push(Item::Fill(if page.is_wide { [255; 4] } else { [239, 239, 239, 255] }, paper));
    // Those before can go on down to the first line.
    let is_shown = |line: usize, last: usize| line <= first + shown && last >= first;
    for paragraph in page.paragraphs.iter().filter(|&text| is_shown(text.line, text.line + text.available)) {
        let indent = (paragraph.indent as f32 * PIXELS * letters) as i32;
        let y = paper.1 + MARGIN + LINE / 2 + (paragraph.line as i32 - first as i32) * LINE;
        let runs = vec![string(BOARDS, paragraph.string)];
        show.push(Item::Text { runs, look, to: (paper.0 + MARGIN + indent, y), room: paragraph.width });
    }
    show.push(top(paper.1));
    Layout { window: paper, ..Layout::new(show).sized(size.0, size.1) }
}
