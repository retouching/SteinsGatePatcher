//! Puts together what the studio and someone else changed in the lines of a video.

use super::Video;
use super::line::Line;

/// What someone else wrote, with what changed here since `base`, the last file that both had.
pub fn merge(base: &Video, ours: &Video, mut theirs: Video) -> Video {
    let lines = |video: &Video| -> Vec<Line> { video.lines().cloned().collect() };
    let (base_lines, our_lines, their_lines) = (lines(base), lines(ours), lines(&theirs));
    let (kept, found) = (pairs(&base_lines, &our_lines), pairs(&base_lines, &their_lines));
    if ours.place != base.place {
        theirs.place = ours.place;
    }
    let (mut added, mut removed) = (Vec::new(), Vec::new());
    for (number, line) in base_lines.iter().enumerate() {
        match (kept[number].map(|ours| &our_lines[ours]), found[number]) {
            (Some(ours), _) if ours == line => {}
            (Some(ours), Some(theirs_at)) => theirs.set(theirs_at, ours.clone()),
            // They took it away, and it was changed here.
            (Some(ours), None) => added.push(ours),
            (None, Some(theirs_at)) if their_lines[theirs_at] == *line => removed.push(theirs_at),
            (None, _) => {}
        }
    }
    removed.sort_unstable();
    removed.into_iter().rev().for_each(|number| drop(theirs.remove(number)));
    added.extend(
        our_lines.iter().enumerate().filter(|(number, _)| !kept.contains(&Some(*number))).map(|(_, line)| line),
    );
    // The same line can have been added on both sides.
    for line in added {
        if !theirs.lines().any(|there| there == line) {
            theirs.add(line.clone());
        }
    }
    theirs
}

/// More lines than this are only compared one to one. No video has so many.
const LARGEST: usize = 4_000_000;

/// Which line of `after` each line of `before` became.
fn pairs(before: &[Line], after: &[Line]) -> Vec<Option<usize>> {
    let mut found = vec![None; before.len()];
    let first = before.iter().zip(after).take_while(|(before, after)| before == after).count();
    let most = before.len().min(after.len()) - first;
    let last = before.iter().rev().zip(after.iter().rev()).take(most).take_while(|(before, after)| before == after);
    let last = last.count();
    (0..first).for_each(|at| found[at] = Some(at));
    (1..=last).for_each(|back| found[before.len() - back] = Some(after.len() - back));

    // The most lines that are the same in both, in the same order.
    let (rows, columns) = (before.len() - last - first, after.len() - last - first);
    if rows * columns > LARGEST {
        changed(before, after, (first..first + rows, first..first + columns), &mut found);
        return found;
    }
    let is_same = |row: usize, column: usize| before[first + row] == after[first + column];
    let mut most = vec![0u32; (rows + 1) * (columns + 1)];
    let at = |row: usize, column: usize| row * (columns + 1) + column;
    for row in (0..rows).rev() {
        for column in (0..columns).rev() {
            most[at(row, column)] = if is_same(row, column) {
                most[at(row + 1, column + 1)] + 1
            } else {
                most[at(row + 1, column)].max(most[at(row, column + 1)])
            };
        }
    }
    let (mut row, mut column) = (0, 0);
    let (mut row_start, mut column_start) = (0, 0);
    loop {
        let is_end = row == rows || column == columns;
        if is_end || is_same(row, column) {
            let (row_end, column_end) = if is_end { (rows, columns) } else { (row, column) };
            let (old, new) = (first + row_start..first + row_end, first + column_start..first + column_end);
            changed(before, after, (old, new), &mut found);
            if is_end {
                return found;
            }
            found[first + row] = Some(first + column);
            (row, column) = (row + 1, column + 1);
            (row_start, column_start) = (row, column);
        } else if most[at(row + 1, column)] >= most[at(row, column + 1)] {
            row += 1;
        } else {
            column += 1;
        }
    }
}

/// Between two lines that did not change, the ones that did. Those that have something in common are the same line.
fn changed(
    before: &[Line],
    after: &[Line],
    (old, new): (std::ops::Range<usize>, std::ops::Range<usize>),
    found: &mut [Option<usize>],
) {
    let is_one_to_one = old.len() == new.len();
    let mut next = new.start;
    for number in old.clone() {
        let line = &before[number];
        let is_like = |other: &Line| other.text == line.text || other.from == line.from || other.to == line.to;
        let there = if is_one_to_one {
            Some(new.start + number - old.start)
        } else {
            (next..new.end).find(|&other| is_like(&after[other]))
        };
        if let Some(there) = there {
            found[number] = Some(there);
            next = there + 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Lines with their times and their words.
    fn file(lines: &[(u32, &str)]) -> String {
        let line = |(from, text): &(u32, &str)| {
            format!("# {text}\n[[line]]\nfrom = {from}\nto = {}\ntext = \"{text}\"\n\n", from + 1)
        };
        lines.iter().map(line).collect()
    }

    fn read(lines: &[(u32, &str)]) -> Video {
        Video::read("a", file(lines).as_bytes())
    }

    fn texts(video: &Video) -> Vec<&str> {
        video.lines().map(|line| line.text.as_str()).collect()
    }

    fn change(video: &mut Video, number: usize, text: &str) {
        let line = Line { text: text.into(), ..video.line(number).clone() };
        video.set(number, line);
    }

    #[test]
    fn both_sides_keep_what_they_changed() {
        let base = read(&[(1, "one"), (3, "two"), (5, "three"), (7, "four")]);
        let mut ours = base.clone();
        change(&mut ours, 1, "deux");
        ours.remove(3);
        ours.add(Line { text: "new".into(), ..base.line(0).clone() });
        ours.set_place([900.0, 900.0]);
        let theirs = read(&[(0, "zero"), (1, "un"), (3, "two"), (5, "trois"), (7, "four")]);
        let merged = merge(&base, &ours, theirs);
        assert_eq!(texts(&merged), ["zero", "un", "new", "deux", "trois"]);
        assert_eq!(merged.place(), [900.0, 900.0]);
        let text = merged.text().unwrap().unwrap();
        assert!(text.contains("# two\n") && text.contains("\"deux\""), "the comments are theirs: {text}");
    }

    #[test]
    fn the_studio_wins_and_nothing_is_lost() {
        let base = read(&[(1, "one"), (3, "two")]);
        let mut ours = base.clone();
        change(&mut ours, 0, "un");
        // The same line on both sides.
        assert_eq!(texts(&merge(&base, &ours, read(&[(1, "uno"), (3, "dos")]))), ["un", "dos"]);
        // They took it away.
        assert_eq!(texts(&merge(&base, &ours, read(&[(3, "two")]))), ["un", "two"]);
        // It was taken away here, and they changed it.
        let mut ours = base.clone();
        ours.remove(0);
        assert_eq!(texts(&merge(&base, &ours, read(&[(1, "uno"), (3, "two")]))), ["uno", "two"]);
        // The same line was added on both sides.
        let both = read(&[(1, "one"), (2, "new"), (3, "two")]);
        assert_eq!(texts(&merge(&base, &both, both.clone())), ["one", "new", "two"]);
    }

    #[test]
    fn a_line_is_found_again() {
        let find = |before: &[(u32, &str)], after: &[(u32, &str)]| {
            let lines = |video: Video| -> Vec<Line> { video.lines().cloned().collect() };
            pairs(&lines(read(before)), &lines(read(after)))
        };
        let [a, b, c] = [(1, "a"), (3, "b"), (5, "c")];
        assert_eq!(find(&[a, b, c], &[a, b, c]), [Some(0), Some(1), Some(2)]);
        assert_eq!(find(&[a, b, c], &[]), [None; 3]);
        assert_eq!(find(&[], &[a]), []);
        assert_eq!(find(&[a, b, c], &[a, (3, "x"), c]), [Some(0), Some(1), Some(2)]);
        assert_eq!(find(&[a, b, c], &[a, (2, "x"), (4, "b"), c]), [Some(0), Some(2), Some(3)]);
        assert_eq!(find(&[a, b, c], &[b, c, a]), [None, Some(0), Some(1)]);
        assert_eq!(find(&[a, a, a], &[a]), [Some(0), None, None]);
    }
}
