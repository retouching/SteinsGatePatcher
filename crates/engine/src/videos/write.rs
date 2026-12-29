//! Writes back only what changed in the file of a video. The regions that nobody changed are copied as they are.

use toml_edit::{Array, ArrayOfTables, DocumentMut, InlineTable, Item, RawString, Table, TableLike, Value};

use super::file::{BOM, KEYS, LINE, PLACE, Region, Source};
use super::line::{Form, Key, Line, Row, Shape, ShapeKey, Surface, Track};
use super::{Entry, Time, Video};
use crate::error::Result;

/// What a table of the file has, in the order to write it. What is as usual is left out.
type Fields = Vec<(&'static str, Field)>;

#[derive(Debug, Clone, PartialEq)]
enum Field {
    Number(f64),
    Flag(bool),
    Text(String),
    Texts(Vec<&'static str>),
    Numbers(Vec<f64>),
    /// The points of a shape.
    Points(Vec<[f64; 2]>),
    /// The path of what a line follows, on a row for each time.
    Rows(Vec<Vec<f64>>),
    Table(Fields),
    /// The shapes, each on its row. There may be none.
    Shapes(Vec<Fields>),
    /// Tables with their own header. There may be none.
    Tables(Vec<Fields>),
}

/// The keys whose value is not the same in two lines.
pub fn changes(old: &Line, new: &Line) -> Vec<&'static str> {
    let (old, new) = (fields(old), fields(new));
    let is_changed = |name: &&str| {
        let find = |fields: &Fields| fields.iter().find(|field| field.0 == *name).map(|field| field.1.clone());
        find(&old) != find(&new)
    };
    KEYS.into_iter().filter(is_changed).collect()
}

fn fields(line: &Line) -> Fields {
    let Line { from, to, text, review, only, shapes, fade, fade_box, track, surface, keys } = line;
    let time = |time: &Time| Field::Number(time.seconds());
    let mut fields = vec![("from", time(from)), ("to", time(to)), ("text", Field::Text(text.clone()))];
    if *review {
        fields.push(("review", Field::Flag(true)));
    }
    if !only.is_empty() {
        fields.push(("only", Field::Texts(only.iter().map(|edition| edition.name()).collect())));
    }
    fields.push(("draw", Field::Shapes(shapes.iter().map(shape_fields).collect())));
    if *fade != [Time::default(); 2] {
        fields.push(("fade", Field::Numbers(fade.iter().map(|time| time.seconds()).collect())));
    }
    if *fade_box {
        fields.push(("fade_box", Field::Flag(true)));
    }
    if let Some(Track { start, turn, path }) = track {
        let mut fields_of_track = vec![("start", time(start))];
        if *turn {
            fields_of_track.push(("turn", Field::Flag(true)));
        }
        fields_of_track.push(("path", rows(path, 2)));
        fields.push(("track", Field::Table(fields_of_track)));
    }
    if let Some(Surface { start, path, fix, blur }) = surface {
        let mut fields_of_surface = vec![("start", time(start))];
        if !blur {
            fields_of_surface.push(("blur", Field::Flag(false)));
        }
        fields_of_surface.push(("path", rows(path, 8)));
        if !fix.is_empty() {
            fields_of_surface.push(("fix", rows(fix, 8)));
        }
        fields.push(("surface", Field::Table(fields_of_surface)));
    }
    fields.push(("key", Field::Tables(keys.iter().map(key_fields).collect())));
    fields
}

/// The rows of a path. The last numbers are left out when they are all zeros.
fn rows<const N: usize>(rows: &[Row<N>], least: usize) -> Field {
    let is_short = rows.iter().all(|row| row.values[least..].iter().all(|&value| value == 0.0));
    let length = if is_short { least } else { N };
    Field::Rows(rows.iter().map(|row| [&[row.at.seconds()], &row.values[..length]].concat()).collect())
}

fn shape_fields(shape: &Shape) -> Fields {
    let Shape { form, color, opacity, turn } = shape;
    let (name, mut others) = match form {
        Form::Rect { at, size } => ("rect", vec![("at", pair(at)), ("size", pair(size))]),
        Form::Oval { at, size } => ("oval", vec![("at", pair(at)), ("size", pair(size))]),
        Form::Pen { points, width } => {
            ("pen", vec![("points", Field::Points(points.clone())), ("width", Field::Number(*width))])
        }
        Form::Polygon { points } => ("polygon", vec![("points", Field::Points(points.clone()))]),
    };
    others.insert(0, ("shape", Field::Text(name.to_owned())));
    others.push(("color", Field::Text(color.to_string())));
    if *opacity != 1.0 {
        others.push(("opacity", Field::Number(*opacity)));
    }
    if *turn != 0.0 {
        others.push(("turn", Field::Number(*turn)));
    }
    others
}

fn pair(pair: &[f64; 2]) -> Field {
    Field::Numbers(pair.to_vec())
}

fn key_fields(key: &Key) -> Fields {
    let Key { at, hold, opacity, bounds, pos, size, turn, blur, shapes } = key;
    let mut fields = vec![("at", Field::Number(at.seconds()))];
    let blur = blur.map(|[x, y]| if x == y { Field::Number(x) } else { pair(&[x, y]) });
    let values = [
        ("opacity", opacity.map(Field::Number)),
        ("box", bounds.map(|bounds| Field::Numbers(bounds.to_vec()))),
        ("pos", pos.as_ref().map(pair)),
        ("size", size.map(Field::Number)),
        ("rot", turn.map(Field::Number)),
        ("blur", blur),
    ];
    fields.extend(values.into_iter().filter_map(|(name, value)| Some((name, value?))));
    fields.push(("draw", Field::Shapes(shapes.iter().map(shape_key_fields).collect())));
    if *hold {
        fields.push(("hold", Field::Flag(true)));
    }
    fields
}

fn shape_key_fields(key: &ShapeKey) -> Fields {
    let ShapeKey { number, at, size, points, width, turn, opacity, color } = key;
    let values = [
        ("number", Some(Field::Number(*number as f64 + 1.0))),
        ("at", at.as_ref().map(pair)),
        ("size", size.as_ref().map(pair)),
        ("points", points.clone().map(Field::Points)),
        ("width", width.map(Field::Number)),
        ("turn", turn.map(Field::Number)),
        ("opacity", opacity.map(Field::Number)),
        ("color", color.map(|color| Field::Text(color.to_string()))),
    ];
    values.into_iter().filter_map(|(name, value)| Some((name, value?))).collect()
}

/// Whole numbers have no point.
fn written(number: f64) -> Value {
    const WHOLE: f64 = 1e15;
    if number.fract() == 0.0 && number.abs() < WHOLE { (number as i64).into() } else { number.into() }
}

/// An array, with each value on its row or all of them on the same one.
fn array(values: impl IntoIterator<Item = Value>, is_in_rows: bool) -> Array {
    let mut array: Array = values.into_iter().collect();
    if is_in_rows {
        array.iter_mut().for_each(|value| value.decor_mut().set_prefix(ROW));
        array.set_trailing_comma(true);
        array.set_trailing("\n");
    }
    array
}

/// What is before a value that has its own row.
const ROW: &str = "\n  ";

impl Field {
    /// Whether there is nothing to write.
    fn is_empty(&self) -> bool {
        matches!(self, Self::Shapes(list) | Self::Tables(list) if list.is_empty())
    }

    fn item(&self) -> Item {
        let numbers = |numbers: &[f64]| Value::from(numbers.iter().map(|&number| written(number)).collect::<Array>());
        Item::Value(match self {
            Self::Number(number) => written(*number),
            Self::Flag(flag) => (*flag).into(),
            Self::Text(text) => text.as_str().into(),
            Self::Texts(texts) => texts.iter().copied().collect::<Array>().into(),
            Self::Numbers(all) => numbers(all),
            Self::Points(points) => array(points.iter().map(|point| numbers(point)), false).into(),
            Self::Rows(rows) => array(rows.iter().map(|row| numbers(row)), rows.len() > 1).into(),
            Self::Shapes(shapes) => array(shapes.iter().map(|shape| inline(shape).into()), true).into(),
            Self::Table(fields) => return Item::Table(table(fields)),
            Self::Tables(tables) => return Item::ArrayOfTables(tables.iter().map(table).collect()),
        })
    }
}

fn table(fields: &Fields) -> Table {
    let mut table = Table::new();
    for (name, field) in fields.iter().filter(|(_, field)| !field.is_empty()) {
        table.insert(name, field.item());
    }
    table
}

fn inline(fields: &Fields) -> InlineTable {
    fields.iter().filter_map(|(name, field)| Some((*name, field.item().into_value().ok()?))).collect()
}

/// Changes what is not the same in a table of the file. `places` tells where the shapes and the keys that could be read
/// are among the others. Comments that lose their place go in `left`.
fn edit(table: &mut dyn TableLike, (old, new): (&Fields, &Fields), places: [Option<&[usize]>; 2], left: &mut String) {
    for (name, _) in old {
        if !new.iter().any(|(other, _)| other == name) {
            take_out(table, name, left);
        }
    }
    for (name, field) in new {
        let former = old.iter().find(|(other, _)| other == name).map(|(_, former)| former);
        if former == Some(field) {
            continue;
        }
        let item = table.get_mut(name);
        match (former, field, item) {
            (Some(Field::Table(old)), Field::Table(new), Some(item)) if item.is_table_like() => {
                if let Some(table) = item.as_table_like_mut() {
                    edit(table, (old, new), [None; 2], left);
                }
            }
            (Some(Field::Shapes(old) | Field::Tables(old)), Field::Shapes(new) | Field::Tables(new), Some(item)) => {
                let places = places[usize::from(matches!(field, Field::Tables(_)))];
                let is_edited = List::of(item).is_some_and(|mut list| {
                    // Without its places, a list that has something else cannot be told apart.
                    let is_known = places.is_some() || list.len() == old.len();
                    if is_known {
                        edit_list(&mut list, old, new, places, left);
                    }
                    is_known
                });
                if !is_edited {
                    put(table, name, field.item());
                }
                if table.get_mut(name).and_then(List::of).is_some_and(|list| list.len() == 0) {
                    take_out(table, name, left);
                }
            }
            _ if field.is_empty() => {}
            _ => put(table, name, field.item()),
        }
    }
}

/// Gives a key another value. The comments around it stay.
fn put(table: &mut dyn TableLike, name: &str, mut item: Item) {
    let old = table.get_mut(name);
    if let (Some(Item::Value(old)), Item::Value(value)) = (&old, &mut item) {
        *value.decor_mut() = old.decor().clone();
    }
    if let Some(old) = old {
        *old = item;
        return;
    }
    // The space before the end of a table stays before it.
    if let (Some(last), Item::Value(value)) = (last_value(table), &mut item) {
        let space = after(last).filter(|space| space.trim().is_empty()).map(str::to_owned);
        if let Some(space) = space {
            last.decor_mut().set_suffix("");
            value.decor_mut().set_suffix(space);
        }
    }
    table.insert(name, item);
}

fn last_value(table: &mut dyn TableLike) -> Option<&mut Value> {
    table.iter_mut().last().and_then(|(_, item)| item.as_value_mut())
}

/// What is between a value and what comes next.
fn after(value: &Value) -> Option<&str> {
    value.decor().suffix().and_then(|suffix| suffix.as_str())
}

/// Takes a key away. The comments that were around it stay, further.
fn take_out(table: &mut dyn TableLike, name: &str, left: &mut String) {
    let names = table.iter().map(|(name, _)| name.to_owned()).skip_while(|other| other != name).skip(1);
    let (key, others) = (table.key(name), names.collect::<Vec<_>>());
    let above = |decor: &toml_edit::Decor| decor.prefix().and_then(|prefix| prefix.as_str()).unwrap_or("").to_owned();
    let (mut comments, mut space) = (String::new(), String::new());
    match table.get(name) {
        Some(Item::Value(value)) => {
            comments = key.map_or_default(|key| above(key.leaf_decor()));
            space = after(value).unwrap_or("").to_owned();
            if !space.trim().is_empty() {
                comments = format!("{comments}{}\n", space.trim());
            }
        }
        // What is just above a header goes with it, and what is further does not.
        Some(Item::Table(table)) => comments = detached(&above(table.decor())),
        Some(Item::ArrayOfTables(tables)) => {
            comments = tables.iter().map(|table| detached(&above(table.decor()))).collect();
        }
        _ => {}
    }
    table.remove(name);
    let is_blank = |space: &str| space.trim().is_empty();
    if others.is_empty()
        && is_blank(&space)
        && let Some(last) = last_value(table).filter(|last| after(last).is_none_or(is_blank))
    {
        last.decor_mut().set_suffix(space);
    }
    if !comments.contains('#') {
        return;
    }
    let is_value = |name: &&String| table.get(name).is_some_and(Item::is_value);
    let next = others.iter().find(is_value).cloned();
    match next.and_then(|next| table.key_mut(&next)) {
        Some(mut key) => {
            let changed = comments + &above(key.leaf_decor());
            key.leaf_decor_mut().set_prefix(changed);
        }
        None => left.push_str(&comments),
    }
}

/// The comments that an empty row separates from what is under them.
fn detached(above: &str) -> String {
    let rows: Vec<_> = above.split_inclusive('\n').collect();
    let end = rows.iter().rposition(|row| row.trim().is_empty()).unwrap_or(0);
    rows[..end].concat()
}

/// The tables of a list, whatever the way they are written.
enum List<'l> {
    Values(&'l mut Array),
    Tables(&'l mut ArrayOfTables),
}

impl<'l> List<'l> {
    fn of(item: &'l mut Item) -> Option<Self> {
        match item {
            Item::Value(Value::Array(array)) => Some(Self::Values(array)),
            Item::ArrayOfTables(tables) => Some(Self::Tables(tables)),
            _ => None,
        }
    }

    fn len(&self) -> usize {
        match self {
            Self::Values(array) => array.len(),
            Self::Tables(tables) => tables.len(),
        }
    }

    fn get(&mut self, at: usize) -> Option<&mut dyn TableLike> {
        match self {
            Self::Values(array) => array.get_mut(at)?.as_inline_table_mut().map(|table| table as &mut dyn TableLike),
            Self::Tables(tables) => tables.get_mut(at).map(|table| table as &mut dyn TableLike),
        }
    }

    fn insert(&mut self, at: usize, fields: &Fields) {
        let array = match self {
            Self::Tables(tables) => return tables.insert(at, table(fields)),
            Self::Values(array) => array,
        };
        let above = |value: &Value| value.decor().prefix().and_then(|prefix| prefix.as_str().map(str::to_owned));
        let is_in_rows = array.iter().any(|value| above(value).is_some_and(|above| above.contains('\n')));
        let mut value = Value::from(inline(fields));
        if is_in_rows && at == array.len() {
            // A comment at the end of the row of the last value stays there.
            let comment = array.trailing().as_str().unwrap_or("").trim_end().to_owned();
            value.decor_mut().set_prefix(comment + ROW);
            array.set_trailing("\n");
        } else if is_in_rows || at > 0 {
            value.decor_mut().set_prefix(if is_in_rows { ROW } else { " " });
        }
        array.insert_formatted(at, value);
    }

    fn remove(&mut self, at: usize, left: &mut String) {
        let words = |text: Option<&RawString>| text.and_then(RawString::as_str).unwrap_or("").to_owned();
        let above = |decor: &toml_edit::Decor| words(decor.prefix()).trim_end().to_owned();
        match self {
            Self::Tables(tables) => left.push_str(&detached(&above(tables.remove(at).decor()))),
            Self::Values(array) => {
                let value = array.remove(at);
                let comments = above(value.decor()) + words(value.decor().suffix()).trim_end();
                if !comments.contains('#') {
                    return;
                }
                // What follows a comment is on another row, or in it.
                let after = |text: String| {
                    let is_apart = text.trim_start_matches([' ', '\t']).starts_with(['\r', '\n', '#']);
                    [&*comments, if is_apart { "" } else { "\n" }, &text].concat()
                };
                if let Some(next) = array.get_mut(at) {
                    let changed = after(words(next.decor().prefix()));
                    next.decor_mut().set_prefix(changed);
                } else {
                    let changed = after(words(Some(array.trailing())));
                    array.set_trailing(changed);
                }
            }
        }
    }
}

fn edit_list(list: &mut List, old: &[Fields], new: &[Fields], places: Option<&[usize]>, left: &mut String) {
    let place = |at: usize| places.map_or(at, |places| places[at]);
    let most = old.len().min(new.len());
    let first = old.iter().zip(new).take_while(|(old, new)| old == new).count();
    let last = old.iter().rev().zip(new.iter().rev()).take_while(|(old, new)| old == new).count().min(most - first);
    let both = first..most - last;
    for at in both.clone() {
        if let Some(table) = list.get(place(at)) {
            edit(table, (&old[at], &new[at]), [None; 2], left);
        }
    }
    for at in (both.end..old.len() - last).rev() {
        list.remove(place(at), left);
    }
    let start = both.end.checked_sub(1).map_or(0, |before| place(before) + 1);
    for (number, fields) in new[both.end..new.len() - last].iter().enumerate() {
        list.insert(start + number, fields);
    }
}

/// Whether something is not as the file says.
pub fn is_changed(video: &Video) -> bool {
    let is_same = |(number, entry): (usize, &Entry)| {
        entry.origin.as_ref().is_some_and(|origin| origin.number == number && origin.former.is_none())
    };
    video.place != video.source.place.0
        || video.entries.len() != video.source.regions.len()
        || !video.entries.iter().enumerate().all(is_same)
}

pub fn write(video: &Video) -> Result<Option<String>> {
    let source = &video.source;
    if let Some(row) = source.broken {
        return Err(video.unreadable(row));
    }
    let bom = if source.data.starts_with(BOM.as_bytes()) { BOM } else { "" };
    if !is_changed(video) {
        return Ok((!source.data.is_empty()).then(|| [bom, &source.text].concat()));
    }

    // What someone else wrote after a line that went away is kept, before the line that came next.
    let is_there = |number: usize| {
        video.entries.iter().any(|entry| entry.origin.as_ref().is_some_and(|origin| origin.number == number))
    };
    let mut others = vec![String::new(); source.regions.len() + 1];
    let mut waiting = String::new();
    for (number, region) in source.regions.iter().enumerate() {
        if is_there(number) {
            others[number] = std::mem::take(&mut waiting);
        } else {
            waiting += &without_line(&source.text[region.at.clone()]);
        }
    }
    others[source.regions.len()] = waiting;

    let is_alone = video.entries.is_empty() && others.concat().trim().is_empty();
    if is_alone && without_place(source).trim().is_empty() {
        return Ok(None);
    }
    let mut out = Output { text: String::new(), next: None, newline: newline(&source.text) };
    out.push(&head(video)?, None);
    out.next = Some(0);
    for entry in &video.entries {
        let Some(origin) = &entry.origin else {
            out.push(&entry.line.written(), None);
            continue;
        };
        let region = &source.regions[origin.number];
        out.push(&others[origin.number], None);
        let text = &source.text[region.at.clone()];
        match &origin.former {
            None => out.push(text, Some(origin.number)),
            Some(former) => {
                let changed = changed_line(text, region, (&former.0, &entry.line));
                let row = || source.row_of(origin.number, LINE, 0);
                out.push(&changed.ok_or_else(|| video.unreadable(row()))?, Some(origin.number));
            }
        }
    }
    out.push(&others[source.regions.len()], None);
    let is_as_before = out.next == Some(source.regions.len());
    let text = if is_as_before { out.text } else { out.text.trim_end().to_owned() + out.newline };
    Ok(Some(bom.to_owned() + &text))
}

struct Output {
    text: String,
    /// The region that comes next in the file that was read, if what was just written is from there.
    next: Option<usize>,
    newline: &'static str,
}

impl Output {
    /// Adds a part, after an empty row unless the file already had them one after the other.
    fn push(&mut self, part: &str, region: Option<usize>) {
        if part.is_empty() {
            return;
        }
        if !self.text.is_empty() && !self.text.ends_with('\n') {
            self.text += self.newline;
        }
        let is_apart = self.text.is_empty() || self.text.ends_with("\n\n") || self.text.ends_with("\n\r\n");
        if (region.is_none() || region != self.next) && !is_apart {
            self.text += self.newline;
        }
        self.text += &if self.newline == "\n" { part.to_owned() } else { with_newlines(part) };
        self.next = region.map(|region| region + 1);
    }
}

fn newline(text: &str) -> &'static str {
    let first = text.find('\n').map_or("", |end| &text[..end]);
    if first.ends_with('\r') { "\r\n" } else { "\n" }
}

/// With the ends of rows of Windows.
fn with_newlines(text: &str) -> String {
    text.replace('\r', "").replace('\n', "\r\n")
}

/// The start of the file, with the place of the words if someone changed it.
fn head(video: &Video) -> Result<String> {
    let source = &video.source;
    let head = source.head();
    if video.place == source.place.0 {
        return Ok(head.to_owned());
    }
    let Some(place) = video.place else { return Ok(head.to_owned()) };
    let unreadable = |_| video.unreadable(1);
    let mut document: DocumentMut = head.parse().map_err(unreadable)?;
    let item = pair(&place).item();
    if document.iter().next().is_none() {
        // There are only comments, which are above.
        let written = format!("{PLACE} = {}\n", item.to_string().trim());
        let comments = head.trim_end();
        return Ok(if comments.is_empty() { written + "\n" } else { format!("{comments}\n{written}\n") });
    }
    put(document.as_table_mut(), PLACE, item);
    Ok(document.to_string())
}

/// What was read before the lines, except the place of the words.
fn without_place(source: &Source) -> String {
    let head = source.head();
    let at = source.place.1.clone().unwrap_or(0..0);
    [&head[..at.start], &head[at.end..]].concat()
}

/// What else there is where a line was.
fn without_line(text: &str) -> String {
    // Nothing can be told from the line where something cannot be read.
    let Ok(mut document) = text.parse::<DocumentMut>() else { return String::new() };
    document.remove(LINE);
    let others = document.to_string();
    if others.trim().is_empty() { String::new() } else { others.trim_start_matches(['\r', '\n']).to_owned() }
}

impl Line {
    /// The line, as a new one is written in a file.
    pub fn written(&self) -> String {
        let mut document = DocumentMut::new();
        document.insert(LINE, Item::ArrayOfTables([table(&fields(self))].into_iter().collect()));
        document.to_string()
    }
}

/// The region of a line that someone changed. Nothing if it cannot be read.
fn changed_line(text: &str, region: &Region, (old, new): (&Line, &Line)) -> Option<String> {
    let mut document: DocumentMut = text.parse().ok()?;
    let line = document.get_mut(LINE)?.as_array_of_tables_mut()?.get_mut(0)?;
    let mut left = String::new();
    edit(line, (&fields(old), &fields(new)), [Some(&region.shapes), Some(&region.keys)], &mut left);
    if !left.is_empty() {
        let trailing = document.trailing().as_str().unwrap_or("").to_owned();
        document.set_trailing(left + &trailing);
    }
    let changed = document.to_string();
    Some(if text.contains("\r\n") { with_newlines(&changed) } else { changed })
}

#[cfg(test)]
mod tests {
    use super::super::Mistake;
    use super::super::file::tests::FILE;
    use super::super::file::{LARGEST, read};
    use super::super::line::Color;
    use super::*;
    use crate::edition::Edition;
    use crate::report::ProblemKind;

    fn video(text: &str) -> Video {
        read("IMV005", text.as_bytes())
    }

    fn written(video: &Video) -> String {
        video.text().unwrap().unwrap()
    }

    /// What changed in the file after a change of the video: the rows that went away, and those that came.
    fn changed(text: &str, change: impl FnOnce(&mut Video)) -> (Vec<String>, Vec<String>) {
        let mut video = video(text);
        change(&mut video);
        let written = written(&video);
        // What is written says the same thing as what is in memory.
        let again = self::video(&written);
        assert_eq!(again.issues, [], "{written}");
        assert_eq!(again.lines().collect::<Vec<_>>(), video.lines().collect::<Vec<_>>(), "{written}");
        assert_eq!(again.place(), video.place());
        let without = |rows: &str, others: &str| {
            let mut others: Vec<_> = others.lines().collect();
            let mut left = Vec::new();
            for row in rows.lines() {
                match others.iter().position(|other| *other == row) {
                    Some(at) => _ = others.remove(at),
                    None => left.push(row.to_owned()),
                }
            }
            left
        };
        (without(text, &written), without(&written, text))
    }

    fn sorted(mut rows: Vec<String>) -> Vec<String> {
        rows.sort_unstable();
        rows
    }

    fn edited(number: usize, edit: impl FnOnce(&mut Line)) -> (Vec<String>, Vec<String>) {
        changed(FILE, |video| {
            let mut line = video.line(number).clone();
            edit(&mut line);
            video.set(number, line);
        })
    }

    fn seconds(seconds: f64) -> Time {
        Time::new(seconds).unwrap()
    }

    #[test]
    fn a_file_that_nobody_changed_stays_as_it_is() {
        let windows = format!("\u{FEFF}{}", FILE.replace('\n', "\r\n"));
        for text in
            [FILE, &windows, "", "# nothing yet", "place=[ 1,2 ]", "[[line]]\nfrom=1\nto=2", "x = [\n\n[[line]]"]
        {
            let mut video = video(text);
            assert_eq!(video.text().unwrap().unwrap_or_default(), text);
            for number in 0..video.len() {
                video.set(number, video.line(number).clone());
            }
            assert_eq!(video.text().unwrap().unwrap_or_default(), text);
        }
        assert_eq!(video(&windows).line(2).text, "Two\nrows");
    }

    #[test]
    fn only_the_keys_that_change_are_written() {
        let one = |old: &str, new: &str| (vec![old.to_owned()], vec![new.to_owned()]);
        assert_eq!(edited(0, |line| line.from = seconds(4.5)), one("from = 4.07 # here", "from = 4.5 # here"));
        assert_eq!(edited(0, |line| line.text = "It's «»".into()), one("text = 'First line'", "text = \"It's «»\""));
        assert_eq!(edited(1, |line| line.fade[1] = seconds(1.0)), one("fade = [0.3, 0]", "fade = [0.3, 1]"));
        assert_eq!(edited(1, |line| line.keys[1].hold = false), (vec!["hold = true".to_owned()], vec![]));
        let row = "  { shape = \"rect\", at = [664, 470], size = [592, 84], color = \"#ffffff\" }, # white";
        let narrow = |line: &mut Line| {
            if let Form::Rect { size, .. } = &mut line.shapes[0].form {
                size[0] = 500.126;
            }
        };
        assert_eq!(edited(1, narrow), one(row, &row.replace("592", "500.13")));
        // The blur of the first row was left out, like in the file.
        let (gone, new) = edited(1, |line| line.surface.as_mut().unwrap().start = seconds(12.0));
        assert_eq!((gone, new), one("start = 10", "start = 12"));
        assert_eq!(changed(FILE, |video| video.set_place([960.0, 1000.0])), {
            one("place = [960, 950.5]   # a bit higher", "place = [960, 1000]   # a bit higher")
        });
    }

    #[test]
    fn comments_stay_when_a_key_goes_away() {
        let (gone, new) = edited(0, |line| line.review = false);
        assert_eq!((gone, new), (vec!["review = true   # is it right?".into()], vec!["# is it right?".into()]));
        let (gone, new) = edited(1, |line| _ = line.remove_shape(0));
        assert_eq!(
            gone,
            [
                "  # the paper",
                "  { shape = \"rect\", at = [664, 470], size = [592, 84], color = \"#ffffff\" }, # white",
                "draw = [{ number = 2, width = 20 }]",
            ]
        );
        assert_eq!(new, ["  # the paper # white", "draw = [{ number = 1, width = 20 }]"]);
        let (gone, new) = edited(1, |line| _ = line.keys.remove(0));
        assert_eq!((sorted(gone).concat(), new), ("# it goes away[[line.key]]at = 11opacity = 0.5".to_owned(), vec![]));
        let (gone, _) = edited(1, |line| line.surface = None);
        assert_eq!(gone.len(), 6);
    }

    #[test]
    fn adds_things_to_a_line() {
        let shape = Shape { turn: 12.0, ..Shape::new(Form::Oval { at: [1.0, 2.0], size: [30.0, 40.0] }, Color::BLACK) };
        let (gone, new) = edited(1, |line| line.shapes.push(shape.clone()));
        assert_eq!(gone, [""; 0]);
        assert_eq!(new, ["  { shape = \"oval\", at = [1, 2], size = [30, 40], color = \"#000000\", turn = 12 },"]);
        let (gone, new) = edited(0, |line| {
            line.shapes.push(shape);
            line.fade = [seconds(0.25); 2];
            line.track = Some(Track {
                start: seconds(5.0),
                turn: false,
                path: vec![
                    Row { at: seconds(6.0), values: [12.346, 5.0, 0.0] },
                    Row { at: seconds(5.0), values: [10.0, 5.0, 0.0] },
                ],
            });
            line.keys.push(Key { at: seconds(5.5), blur: Some([2.0; 2]), ..Key::default() });
        });
        assert_eq!(gone, [""; 0]);
        let expected = "draw = [\n  { shape = \"oval\", at = [1, 2], size = [30, 40], color = \"#000000\", turn = 12 },\n]\n\
                        fade = [0.25, 0.25]\n\n[line.track]\nstart = 5\npath = [\n  [5, 10, 5],\n  [6, 12.35, 5],\n]\n\n\
                        [[line.key]]\nat = 5.5\nblur = 2";
        let (new, expected): (Vec<_>, Vec<_>) =
            (new.join("\n").lines().map(str::to_owned).collect(), expected.lines().collect());
        assert!(
            expected.iter().filter(|row| !row.is_empty() && **row != "]").all(|row| new.iter().any(|new| new == row)),
            "{new:#?}"
        );
        // A key before the others, and one between them.
        let at = |line: &mut Line, at: f64| line.keys.push(Key { at: seconds(at), turn: Some(3.0), ..Key::default() });
        let (gone, new) = edited(1, |line| [10.5, 12.0].into_iter().for_each(|time| at(line, time)));
        assert_eq!(gone, [""; 0]);
        assert_eq!(new.iter().filter(|row| *row == "rot = 3").count(), 2);
    }

    #[test]
    fn adds_removes_and_moves_lines() {
        let new = Line { from: seconds(9.0), to: seconds(9.5), text: "New".into(), ..Line::default() };
        let (gone, rows) = changed(FILE, |video| assert_eq!(video.add(new.clone()), 1));
        assert_eq!((gone, sorted(rows).concat()), (vec![], "[[line]]from = 9text = \"New\"to = 9.5".to_owned()));

        let mut video = video(FILE);
        video.remove(1);
        let start = FILE.find("# On the screen").unwrap();
        let end = FILE.find("[[line]]\nfrom = 20").unwrap();
        assert_eq!(written(&video), [&FILE[..start], &FILE[end..]].concat());

        // What someone wrote after the last line is not a part of it.
        video.remove(1);
        assert!(written(&video).ends_with("# is it right?\n\n[studio]\nzoom = 2\n"), "{}", written(&video));
        video.remove(0);
        let left = written(&video);
        assert!(
            left.contains("# --- first part ---") && left.contains("zoom = 2") && !left.contains("Okabe"),
            "{left}"
        );

        let mut video = self::video(FILE);
        video.shift(2, 0);
        let moved = written(&video);
        let places =
            ["# --- first", "from = 20", "[studio]", "# Okabe", "# On the screen"].map(|text| moved.find(text));
        assert!(places.is_sorted() && places[0].is_some(), "{moved}");
        assert_eq!(self::video(&moved).line(0), video.line(0));
        assert!(!moved.contains("\n\n\n") && moved.ends_with("hold = true\n"), "{moved}");
        // Back to where it was.
        video.shift(0, 2);
        assert_eq!(written(&video), FILE);
    }

    #[test]
    fn a_new_file() {
        let mut video = Video::new("Prologue01");
        assert_eq!(video.text().unwrap(), None);
        video.set_place([960.0, 900.0]);
        assert_eq!(video.text().unwrap(), None, "there is nothing to place");
        let line = |from: f64, text: &str| Line {
            from: seconds(from),
            to: seconds(from + 1.0),
            text: text.into(),
            ..Line::default()
        };
        video.add(line(3.0, "Two\n\"rows\""));
        video.add(line(1.0, "Before"));
        let expected = "place = [960, 900]\n\n[[line]]\nfrom = 1\nto = 2\ntext = \"Before\"\n\n\
                        [[line]]\nfrom = 3\nto = 4\ntext = \"\"\"\nTwo\n\"rows\"\"\"\"\n";
        let text = written(&video);
        assert_eq!(self::video(&text).line(1).text, "Two\n\"rows\"", "{text}");
        assert_eq!(
            text.split("text = ").take(2).collect::<String>(),
            expected.split("text = ").take(2).collect::<String>()
        );
    }

    #[test]
    fn the_file_goes_away_with_its_last_line() {
        let line = "[[line]]\nfrom = 1\nto = 2\ntext = \"a\"\n";
        let left = |text: String| {
            let mut video = video(&text);
            while !video.is_empty() {
                video.remove(0);
            }
            video.text().unwrap()
        };
        assert_eq!(left(line.into()), None);
        assert_eq!(left(format!("place = [\n  1, 2\n]\n\n# note of the line\n{line}\n{line}")), None);
        for other in ["# mine\n", "zoom = 2\n", "place = [1, 2] # mine\n"] {
            assert_eq!(left(format!("{other}\n{line}")).unwrap(), other);
        }
        assert_eq!(left(format!("{line}\n[studio]\nzoom = 2\n")).unwrap(), "[studio]\nzoom = 2\n");
        assert_eq!(left(format!("{line}\n# mine\n")).unwrap(), "# mine\n");
    }

    #[test]
    fn a_mistake_only_stops_its_line() {
        let line = "[[line]]\nfrom = 1\nto = 2\ntext = \"a\"\n";
        for (broken, row) in [
            ("[[line]]\nfrom = 1\ntext = \"abc\nto = 2\n", 7),
            ("[[line]]\nfrom = 1\ntext = \"\"\"abc\nto = 2\n", 8),
            ("[[line]]\nfrom = 1\ndraw = [ { shape = \"rect\",\nto = 2\n", 8),
            ("[[line]]\nfrom = 1\nblah blah\nto = 2\n", 7),
            ("[[line]]\nfrom = 1\nfrom = 2\nto = 3\n", 7),
        ] {
            let mut video = video(&format!("{line}{broken}{line}"));
            assert_eq!(video.len(), 3, "{broken}");
            assert_eq!([video.line(0), video.line(2)].map(|line| line.text.as_str()), ["a", "a"]);
            let issues = &video.entries[1].issues;
            assert!(issues.iter().any(|issue| issue.kind == ProblemKind::Video(Mistake::Unreadable)), "{broken}");
            assert!(issues.iter().any(|issue| issue.row == row), "{broken} {issues:?}");
            assert_eq!(video.accepted(Edition::English).count(), 2);

            // The others can still change, and this one waits for someone to repair it.
            let changed = Line { text: "b".into(), ..video.line(2).clone() };
            video.set(2, changed);
            assert_eq!(written(&video), format!("{line}{broken}{}", line.replace("\"a\"", "\"b\"")));
            video.set(1, Line { text: "b".into(), ..video.line(1).clone() });
            assert!(matches!(video.text(), Err(crate::Error::BadText { line: 5, .. })), "{broken}");
            video.remove(1);
            assert!(!written(&video).contains("from = 1\nblah"));
        }
        // A part of the file that is right, but that is there twice.
        let twice = video(&format!("{line}[studio]\na = 1\n{line}[studio]\nb = 1\n"));
        assert_eq!((twice.len(), twice.issues.len(), twice.issues[0].row), (2, 1, 11));
        let head = video(&format!("place = [1\n{line}"));
        assert_eq!((head.len(), head.issues[0].row), (1, 1));
        assert_eq!(head.accepted(Edition::English).count(), 1);
    }

    #[test]
    fn a_header_in_a_text_is_a_text() {
        let text =
            "[[line]]\nfrom = 1\nto = 2\ntext = \"\"\"\n[[line]]\n# not a comment\"\"\"\n[[line]]\nfrom = 3\nto = 4\n";
        let mut video = video(text);
        assert_eq!((video.len(), video.line(0).text.as_str()), (2, "[[line]]\n# not a comment"));
        video.remove(1);
        assert_eq!(written(&video), &text[..text.rfind("[[line]]").unwrap()]);
    }

    #[test]
    fn files_that_are_something_else() {
        for text in
            ["line = 3", "line = []", "line = [{ from = 1, to = 2 }]", "[line]\nfrom = 1", "\n\nline = \"[[line]]\""]
        {
            let mut video = video(text);
            assert_eq!(video.issues.len(), 1, "{text}");
            assert_eq!(video.issues[0].kind, ProblemKind::Video(Mistake::BadValue("line")));
            video.add(Line::default());
            assert!(video.text().is_err());
        }
        let video = read("a", &[b'a', 0xFF]);
        assert_eq!((video.issues[0].kind.clone(), video.text().is_err()), (ProblemKind::NotUtf8, true));
        let video = read("a", &vec![b'\n'; LARGEST + 1]);
        assert_eq!(video.issues[0].kind, ProblemKind::Video(Mistake::TooLarge));
    }

    #[test]
    fn what_could_not_be_read_stays_until_it_changes() {
        let text = "[[line]]\nfrom = 1\nto = \"end\"\nreview = \"no\"\ndraw = [\n  { shape = \"star\" },\n  { shape = \"oval\", at = [1, 2], size = [3, 4], color = \"#fff\" },\n]\n";
        let mut video = video(text);
        let mut line = Line { to: seconds(3.0), ..video.line(0).clone() };
        line.shapes[0].turn = 5.0;
        video.set(0, line);
        let keys: Vec<_> = video.entries[0].issues.iter().map(|issue| issue.key).collect();
        assert_eq!(keys, ["review"]);
        assert_eq!(written(&video), text.replace("\"end\"", "3").replace("\"#fff\" }", "\"#fff\", turn = 5 }"));
    }

    #[test]
    fn a_comment_does_not_hide_the_end_of_a_list() {
        let text = "[[line]]\nfrom = 1\nto = 2\ntext = \"a\"\ndraw = [\n  \
                    { shape = \"rect\", at = [1, 2], size = [3, 4], color = \"#fff\" }, # white\n  \
                    { shape = \"rect\", at = [2, 3], size = [3, 4], color = \"#000\" }\n]\n";
        let mut video = video(text);
        assert_eq!(video.accepted(Edition::English).count(), 1);
        let mut line = video.line(0).clone();
        line.remove_shape(1);
        video.set(0, line);
        let written = written(&video);
        assert_eq!(self::video(&written).accepted(Edition::English).count(), 1, "{written}");
    }

    #[test]
    fn a_new_place_has_the_ends_of_rows_of_the_file() {
        let mut video = video("[[line]]\r\nfrom = 1\r\nto = 2\r\n");
        video.set_place([960.0, 900.0]);
        let text = written(&video);
        assert!(!text.replace("\r\n", "").contains('\n'), "{text:?}");
    }
}
