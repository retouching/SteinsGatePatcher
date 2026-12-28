//! Adds texts to a scene, and takes others away.
//!
//! The versions of the game cut some dialogues in another way: two texts of one are a single one in another. In the
//! code of a scene, each text is the same few instructions: a place where the game can be saved, the text, then a wait
//! for the player.

use std::collections::{BTreeMap, HashMap};
use std::ops::Range;

use crate::error::{Error, Result};
use crate::sc3::{Parts, Script, Token, Tokens, code};
use crate::scene::text_shown;

/// Something that changes in the texts of a scene.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Edit<'a> {
    Show(Show<'a>),
    /// A text that does not show any more.
    Hide(usize),
}

/// One more text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Show<'a> {
    /// Where it goes in the code.
    pub at: usize,
    /// Whether what jumps there shows it.
    pub is_first: bool,
    /// The name of who speaks, as it is in the strings.
    pub name: Option<&'a [u8]>,
    /// What the instruction says of the voice. Nothing for a text without one.
    pub voice: &'a [u8],
}

/// What comes before a text: the place where the game can be saved, whose number is after these bytes.
const SAVE: [u8; 3] = [0x01, 0x09, 0x00];
const READY: [u8; 6] = [0x01, 0x11, 0x01, 0x01, 0x11, 0x02];
/// Another instruction that has the number of its own place.
const LINK: [u8; 3] = [0x10, 0x22, 0x0A];
/// Shows a text, whose number is after what the instruction says of the voice.
const SHOW: [u8; 4] = [0x01, 0x0B, 0x01, 0x0C];
const SILENT: [u8; 4] = [0x00, 0x80, 0x00, 0x00];
const SPOKEN: u8 = 0x03;
const WAIT: [u8; 3] = [0x01, 0x0D, 0x00];
/// The end of the page, then of the string: a text before anyone writes it.
const EMPTY: [u8; 2] = [0x03, code::END];

/// Changes the texts that a scene shows, and gives the numbers of the new ones. The others keep theirs, and so do the
/// places where the game can be saved: a save made before goes on at the same text.
pub fn change(script: &Script, edits: &[Edit]) -> Result<(Script, Vec<usize>)> {
    let bad = |reason: &str| Error::game_file(&script.name, reason);
    let Parts { labels, code, mut places, mut strings } = script.parts()?;
    let (texts, known) = (texts(&code), places.len());
    let mut added = Vec::new();
    // What goes away and what comes at each position.
    let mut changes = BTreeMap::<usize, Change>::new();
    for edit in edits {
        match edit {
            &Edit::Show(Show { at, is_first, name, voice }) => {
                let [place, string] = [places.len(), strings.len()].map(|number| u16::try_from(number).ok());
                let numbers = place.zip(string).filter(|_| at <= code.len());
                let (place, string) = numbers.ok_or_else(|| bad("no room for more texts"))?;
                let change = changes.entry(at).or_default();
                places.push(at);
                change.places.push((usize::from(place), change.code.len()));
                change.is_first |= is_first;
                change.code.extend(SAVE.into_iter().chain(place.to_le_bytes()).chain(READY));
                change.code.extend(SHOW);
                match voice {
                    [] => change.code.extend(SILENT),
                    voice => change.code.extend([SPOKEN].iter().chain(voice)),
                }
                change.code.extend(string.to_le_bytes().into_iter().chain(WAIT));
                let name = name.map(|name| [&[code::NAME], name, &[code::NAME_END]].concat());
                strings.push([name.unwrap_or_default(), EMPTY.to_vec()].concat());
                added.push(string.into());
            }
            Edit::Hide(text) => {
                let block = texts.get(text).ok_or_else(|| bad("a text is not where it should be"))?;
                changes.entry(block.start).or_default().removed = block.len();
                strings[*text] = blank(&strings[*text]).ok_or_else(|| bad("a text cannot be read"))?;
            }
        }
    }

    let mut new = Vec::with_capacity(code.len() + changes.values().map(|change| change.code.len()).sum::<usize>());
    // The end of what was copied so far. After each change: its position, and where the code goes on.
    let (mut done, mut moves) = (0, Vec::new());
    for (&at, change) in &changes {
        if at < done {
            return Err(bad("two changes at the same place"));
        }
        new.extend_from_slice(&code[done..at]);
        let start = new.len();
        new.extend_from_slice(&change.code);
        moves.push((at, start, new.len(), change));
        done = at + change.removed;
    }
    new.extend_from_slice(&code[done..]);
    // Where something is now. `is_before` says whether what was where a new text goes is before it.
    let moved = |at: usize, is_before: &dyn Fn(&Change) -> bool| {
        let last = moves.partition_point(|&(start, ..)| start <= at).checked_sub(1).map(|last| &moves[last]);
        let Some(&(start, before, after, change)) = last else { return at };
        if at == start && is_before(change) { before } else { after + (at - start).saturating_sub(change.removed) }
    };
    for (number, place) in places.iter_mut().enumerate().take(known) {
        // A place where the game can be saved stays at its own text, and what a call comes back to goes on with the
        // new one.
        let own = |instruction: &[u8]| {
            let instruction = [instruction, &(number as u16).to_le_bytes()].concat();
            code.get(*place..).is_some_and(|code| code.starts_with(&instruction))
        };
        let is_after_a_call = !own(&SAVE) && !own(&LINK);
        *place = moved(*place, &|_| is_after_a_call);
    }
    for &(_, start, _, change) in &moves {
        change.places.iter().for_each(|&(place, at)| places[place] = start + at);
    }
    // The first label is the start of the code.
    let labels = labels.iter().map(|&label| moved(label, &|change| label == 0 || change.is_first)).collect();
    let script = Script::from_parts(&script.name, &Parts { labels, code: new, places, strings })?;
    Ok((script, added))
}

/// A string without its text: only the name of who speaks stays, since other texts are found from it.
fn blank(string: &[u8]) -> Option<Vec<u8>> {
    let tokens = Tokens::read(string).ok()?;
    let name = tokens.places().find(|(_, token)| matches!(token, Token::Code(code::NAME_END, _)));
    Some([&string[..name.map_or(0, |(end, _)| end)], &EMPTY].concat())
}

#[derive(Default)]
struct Change {
    removed: usize,
    code: Vec<u8>,
    /// The new places where the game can be saved, and where they are in this code.
    places: Vec<(usize, usize)>,
    is_first: bool,
}

/// The instructions of each text of a scene, for those that have all of them.
fn texts(code: &[u8]) -> HashMap<usize, Range<usize>> {
    let mut texts = HashMap::new();
    let mut at = 0;
    while at < code.len() {
        let Some((text, length)) = text_shown(&code[at..]) else {
            at += 1;
            continue;
        };
        let end = at + length;
        let start = at.checked_sub(SAVE.len() + 2 + READY.len());
        let is_whole = |&start: &usize| code[start..].starts_with(&SAVE) && code[..at].ends_with(&READY);
        if let Some(start) = start.filter(is_whole)
            && code[end..].starts_with(&WAIT)
        {
            texts.insert(text, start..end + WAIT.len());
        }
        at = end;
    }
    texts
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{P, dialogue, letters, plain, whole_scene};

    /// Length of the instructions of a text without a voice.
    const BLOCK: usize = 24;

    fn scene() -> Script {
        let texts =
            [dialogue("Rintaro", "“Who is it?”"), dialogue("", "I open the door."), dialogue("Mayuri", "“Me.”")];
        whole_scene("SG00_01.SCX", &texts)
    }

    fn show(at: usize) -> Show<'static> {
        Show { at, ..Show::default() }
    }

    /// The numbers of the texts, in the order of the code.
    fn order(script: &Script) -> Vec<usize> {
        let mut texts: Vec<_> = texts(script.code()).into_iter().collect();
        texts.sort_by_key(|(_, block)| block.start);
        texts.into_iter().map(|(text, _)| text).collect()
    }

    #[test]
    fn a_new_text_goes_between_two_others() {
        let name = letters("Mayuri", P);
        let voice = [0xC0, 1, 0, 0, 0x28, 0x0A, 0xA0, 5, 0, 0, 0x80, 0, 0, 0];
        let text = Show { name: Some(&name), voice: &voice, ..show(BLOCK) };
        let (script, added) = change(&scene(), &[Edit::Show(text)]).unwrap();
        assert_eq!((added, order(&script)), (vec![3], vec![0, 3, 1, 2]));
        assert_eq!(script.string(3), [&[code::NAME], &name[..], &[code::NAME_END, 0x03, code::END]].concat());
        assert!(script.code()[BLOCK..].windows(voice.len()).any(|part| part == voice));

        // The game goes on from each save at the text that it was made at.
        let parts = script.parts().unwrap();
        let blocks = texts(&parts.code);
        assert_eq!([0, 1, 2, 3].map(|text| blocks[&text].start), [0, 1, 2, 3].map(|text| parts.places[text]));
        // What jumps to the second text does not show the new one.
        assert_eq!(parts.labels, [0, 1, 2].map(|text| parts.places[text]));
    }

    #[test]
    fn a_jump_can_show_the_new_text() {
        let first = Show { is_first: true, ..show(BLOCK) };
        let parts = change(&scene(), &[Edit::Show(first)]).unwrap().0.parts().unwrap();
        assert_eq!(parts.labels, [0, BLOCK, 3 * BLOCK]);
        assert_eq!(parts.places, [0, 2 * BLOCK, 3 * BLOCK, BLOCK]);
    }

    #[test]
    fn a_call_comes_back_before_the_new_text() {
        let mut parts = scene().parts().unwrap();
        parts.places.push(BLOCK);
        let script = Script::from_parts("SG00_01.SCX", &parts).unwrap();
        let changed = change(&script, &[Edit::Show(show(BLOCK))]).unwrap().0;
        assert_eq!(changed.parts().unwrap().places, [0, 2 * BLOCK, 3 * BLOCK, BLOCK, BLOCK]);
    }

    #[test]
    fn new_texts_stay_in_order() {
        let edits = [0, BLOCK, BLOCK, 3 * BLOCK].map(|at| Edit::Show(show(at)));
        let (script, added) = change(&scene(), &edits).unwrap();
        assert_eq!((added, order(&script)), (vec![3, 4, 5, 6], vec![3, 0, 4, 5, 1, 2, 6]));
        assert_eq!(script.parts().unwrap().labels, [0, 4 * BLOCK, 5 * BLOCK]);
        assert_eq!(change(&scene(), &[]).unwrap().0.parts().unwrap(), scene().parts().unwrap());
    }

    #[test]
    fn a_hidden_text_keeps_the_name_of_who_speaks() {
        let edits = [Edit::Hide(2), Edit::Show(show(BLOCK)), Edit::Hide(1)];
        let (script, added) = change(&scene(), &edits).unwrap();
        assert_eq!((added, order(&script)), (vec![3], vec![0, 3]));
        assert_eq!(script.string(1), [0x03, code::END]);
        assert_eq!(
            script.string(2),
            [&[code::NAME], &letters("Mayuri", P)[..], &[code::NAME_END, 3, code::END]].concat()
        );
        assert_eq!(script.string(0), scene().string(0));
        // Labels and saves of a text that is gone lead to what follows it.
        let parts = script.parts().unwrap();
        assert_eq!((parts.labels, parts.places), (vec![0, 2 * BLOCK, 2 * BLOCK], vec![0, 2 * BLOCK, 2 * BLOCK, BLOCK]));
    }

    #[test]
    fn refuses_what_does_not_suit_the_scene() {
        let whole = scene();
        assert!(change(&whole, &[Edit::Show(show(3 * BLOCK + 1))]).is_err(), "after the end");
        assert!(change(&whole, &[Edit::Hide(3)]).is_err(), "unknown");
        assert!(change(&whole, &[Edit::Hide(1), Edit::Show(show(BLOCK + 4))]).is_err(), "inside another one");

        // A text without its other instructions, as those of the menus.
        let mut parts = whole.parts().unwrap();
        parts.code.truncate(3 * BLOCK - WAIT.len());
        let cut = Script::from_parts("SG00_01.SCX", &parts).unwrap();
        assert!(change(&cut, &[Edit::Hide(2)]).is_err());
        parts.strings[2] = plain("Me", P);
        parts.code.extend(WAIT);
        let without_name = Script::from_parts("SG00_01.SCX", &parts).unwrap();
        assert_eq!(change(&without_name, &[Edit::Hide(2)]).unwrap().0.string(2), [0x03, code::END]);
    }
}
