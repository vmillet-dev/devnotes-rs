//! A table edited from its tools, shown while the caret is in one (the reference's
//! `TABLE_TOOLS`): a row or a column added after the caret's, the caret's row or column taken
//! out, the table taken out. A caret in a cell is the table's path, its row and its column.

use crate::model::{Block, Cell, Document, Position, Selection};
use crate::tree;

/// A new table: a header row and two rows, three columns, as the reference inserted one.
pub fn insert(document: &mut Document, selection: &Selection) -> Selection {
    let after = crate::edit::after_top(document, selection);
    let row = || vec![Cell::new(); 3];
    document
        .blocks
        .insert(after, Block::Table(vec![row(), row(), row()]));
    caret(vec![after, 0, 0])
}

fn caret(path: Vec<usize>) -> Selection {
    Selection::caret(Position { path, offset: 0 })
}

/// The table the caret is in: its path, the caret's row and column.
pub fn cell_of(document: &Document, path: &[usize]) -> Option<(Vec<usize>, usize, usize)> {
    let (table, at) = path.split_at(path.len().checked_sub(2)?);
    matches!(tree::block(document, table), Some(Block::Table(_)))
        .then(|| (table.to_vec(), at[0], at[1]))
}

fn rows_mut<'a>(document: &'a mut Document, table: &[usize]) -> Option<&'a mut Vec<Vec<Cell>>> {
    let (blocks, index) = tree::siblings_mut(document, table)?;
    match &mut blocks[index] {
        Block::Table(rows) => Some(rows),
        _ => None,
    }
}

pub fn add_row_after(document: &mut Document, selection: &Selection) -> Selection {
    let Some((table, row, column)) = cell_of(document, &selection.head.path) else {
        return selection.clone();
    };
    if let Some(rows) = rows_mut(document, &table) {
        let width = rows[row].len();
        rows.insert(row + 1, vec![Cell::new(); width]);
    }
    caret([table.as_slice(), &[row + 1, column]].concat())
}

pub fn add_column_after(document: &mut Document, selection: &Selection) -> Selection {
    let Some((table, row, column)) = cell_of(document, &selection.head.path) else {
        return selection.clone();
    };
    if let Some(rows) = rows_mut(document, &table) {
        for cells in rows.iter_mut() {
            cells.insert((column + 1).min(cells.len()), Cell::new());
        }
    }
    caret([table.as_slice(), &[row, column + 1]].concat())
}

pub fn delete_row(document: &mut Document, selection: &Selection) -> Selection {
    let Some((table, row, column)) = cell_of(document, &selection.head.path) else {
        return selection.clone();
    };
    let left = rows_mut(document, &table).map_or(0, |rows| {
        rows.remove(row);
        rows.len()
    });
    if left == 0 {
        return delete(document, selection);
    }
    let row = row.min(left - 1);
    clamped(document, [table.as_slice(), &[row, column]].concat())
}

pub fn delete_column(document: &mut Document, selection: &Selection) -> Selection {
    let Some((table, row, column)) = cell_of(document, &selection.head.path) else {
        return selection.clone();
    };
    let mut left = 0;
    if let Some(rows) = rows_mut(document, &table) {
        for cells in rows.iter_mut() {
            if column < cells.len() {
                cells.remove(column);
            }
            left = left.max(cells.len());
        }
    }
    if left == 0 {
        return delete(document, selection);
    }
    clamped(
        document,
        [table.as_slice(), &[row, column.min(left - 1)]].concat(),
    )
}

/// The whole table out; the caret where it stood, on the next text.
pub fn delete(document: &mut Document, selection: &Selection) -> Selection {
    let Some((table, _, _)) = cell_of(document, &selection.head.path) else {
        return selection.clone();
    };
    if let Some((blocks, index)) = tree::siblings_mut(document, &table) {
        blocks.remove(index);
        if blocks.is_empty() {
            blocks.push(Block::Paragraph(Vec::new()));
        }
    }
    clamped(document, table)
}

fn clamped(document: &Document, path: Vec<usize>) -> Selection {
    Selection::caret(tree::clamp(document, &Position { path, offset: 0 }))
}

/// Tab in a cell: the next one, a new row past the last; Shift+Tab the one before.
pub fn step(document: &mut Document, selection: &Selection, back: bool) -> Selection {
    let Some((table, row, column)) = cell_of(document, &selection.head.path) else {
        return selection.clone();
    };
    let Some(Block::Table(rows)) = tree::block(document, &table) else {
        return selection.clone();
    };
    let width = rows[row].len();
    let (row, column) = match (back, column + 1 < width, column > 0) {
        (false, true, _) => (row, column + 1),
        (false, false, _) if row + 1 < rows.len() => (row + 1, 0),
        (false, false, _) => {
            return add_row_after(document, &caret([table.as_slice(), &[row, 0]].concat()));
        }
        (true, _, true) => (row, column - 1),
        (true, _, false) if row > 0 => (row - 1, rows[row - 1].len().saturating_sub(1)),
        (true, _, false) => return selection.clone(),
    };
    caret([table.as_slice(), &[row, column]].concat())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{read, write};

    const TABLE: &str = "x\n\n| a | b |\n| --- | --- |\n| c | d |\n\ny";

    fn at(path: &[usize]) -> Selection {
        caret(path.to_vec())
    }

    /// Each row as its cells' text.
    fn cells(document: &Document) -> Vec<Vec<String>> {
        document
            .blocks
            .iter()
            .find_map(|block| match block {
                Block::Table(rows) => Some(rows),
                _ => None,
            })
            .map(|rows| {
                let row =
                    |row: &Vec<Cell>| row.iter().map(|cell| crate::inlines::plain(cell)).collect();
                rows.iter().map(row).collect()
            })
            .unwrap_or_default()
    }

    type Edit = fn(&mut Document, &Selection) -> Selection;

    fn after(edit: Edit, row: usize, column: usize) -> (Vec<Vec<String>>, Vec<usize>) {
        let mut document = read(TABLE);
        let selection = edit(&mut document, &at(&[1, row, column]));
        (cells(&document), selection.head.path)
    }

    #[test]
    fn a_new_table_goes_after_the_top_block_three_rows_of_three_columns() {
        for (markdown, path, landed) in [
            ("a\n\nb", vec![0], 1),
            ("- a\n- b", vec![0, 1, 0], 1),
            ("a", vec![7], 1),
        ] {
            let mut document = read(markdown);
            let selection = insert(&mut document, &at(&path));
            assert_eq!(selection, at(&[landed, 0, 0]));
            assert_eq!(cells(&document), vec![vec![String::new(); 3]; 3]);
            assert!(matches!(document.blocks[landed], Block::Table(_)));
        }
    }

    #[test]
    fn a_cell_is_its_table_its_row_and_its_column() {
        let document = read("- | a | b |\n  | --- | --- |\n  | c | d |\n- e");

        assert_eq!(
            cell_of(&document, &[0, 0, 0, 1, 0]),
            Some((vec![0, 0, 0], 1, 0))
        );
        for path in [&[0, 1, 0][..], &[0], &[]] {
            assert_eq!(cell_of(&document, path), None, "{path:?}");
        }
    }

    #[test]
    fn a_row_is_added_under_the_caret_s() {
        assert_eq!(
            after(add_row_after, 0, 1),
            (
                vec![
                    vec!["a".into(), "b".into()],
                    vec![String::new(); 2],
                    vec!["c".into(), "d".into()]
                ],
                vec![1, 1, 1]
            )
        );
        assert_eq!(after(add_row_after, 1, 0).1, [1, 2, 0]);
    }

    #[test]
    fn a_column_is_added_right_of_the_caret_s() {
        assert_eq!(
            after(add_column_after, 1, 0),
            (
                vec![
                    vec!["a".into(), String::new(), "b".into()],
                    vec!["c".into(), String::new(), "d".into()]
                ],
                vec![1, 1, 1]
            )
        );
        assert_eq!(after(add_column_after, 0, 1).0[0], ["a", "b", ""]);
    }

    /// Imported, a row can hold fewer cells than the others.
    #[test]
    fn a_column_is_added_at_the_end_of_a_row_too_short() {
        let cell = |text: &str| vec![crate::Inline::text(text)];
        let mut document = Document {
            blocks: vec![Block::Table(vec![
                vec![cell("a"), cell("b")],
                vec![cell("c")],
            ])],
        };

        add_column_after(&mut document, &at(&[0, 0, 1]));
        assert_eq!(cells(&document), [vec!["a", "b", ""], vec!["c", ""]]);
        delete_column(&mut document, &at(&[0, 0, 2]));
        assert_eq!(cells(&document), [vec!["a", "b"], vec!["c", ""]]);
    }

    #[test]
    fn the_caret_s_row_goes_and_the_caret_is_in_the_one_that_takes_its_place() {
        assert_eq!(
            after(delete_row, 0, 1),
            (vec![vec!["c".into(), "d".into()]], vec![1, 0, 1])
        );
        assert_eq!(
            after(delete_row, 1, 1),
            (vec![vec!["a".into(), "b".into()]], vec![1, 0, 1])
        );
    }

    #[test]
    fn the_caret_s_column_goes_and_the_caret_is_in_the_one_that_takes_its_place() {
        assert_eq!(
            after(delete_column, 1, 0),
            (vec![vec!["b".into()], vec!["d".into()]], vec![1, 1, 0])
        );
        assert_eq!(after(delete_column, 1, 1).1, [1, 1, 0]);
    }

    #[test]
    fn the_last_row_or_the_last_column_takes_the_table_with_it() {
        for edit in [delete_row as Edit, delete_column] {
            let mut document = read("x\n\n| a |\n| --- |\n\ny");
            let selection = edit(&mut document, &at(&[1, 0, 0]));
            assert_eq!(write(&document), "x\n\ny");
            assert_eq!(selection, at(&[1]));
        }
    }

    #[test]
    fn a_table_deleted_leaves_the_caret_in_the_next_text() {
        let mut document = read(TABLE);
        assert_eq!(delete(&mut document, &at(&[1, 0, 1])), at(&[1]));
        assert_eq!(write(&document), "x\n\ny");
    }

    #[test]
    fn a_table_deleted_alone_leaves_a_paragraph_to_type_in() {
        for markdown in ["| a |\n| --- |", "> | a |\n> | --- |"] {
            let mut document = read(markdown);
            let path = tree::leaves(&document).remove(0);
            let selection = delete(&mut document, &at(&path));
            let left = tree::leaves(&document);
            assert_eq!(left.len(), 1, "{markdown}");
            assert_eq!(selection, at(&left[0]));
        }
    }

    #[test]
    fn tab_goes_to_the_next_cell_and_shift_tab_to_the_one_before() {
        let mut document = read(TABLE);
        for (from, back, to) in [
            ([0, 0], false, [0, 1]),
            ([0, 1], false, [1, 0]),
            ([1, 1], true, [1, 0]),
            ([1, 0], true, [0, 1]),
            ([0, 0], true, [0, 0]),
        ] {
            let from = at(&[1, from[0], from[1]]);
            assert_eq!(step(&mut document, &from, back), at(&[1, to[0], to[1]]));
        }
        assert_eq!(cells(&document).len(), 2);
    }

    #[test]
    fn tab_past_the_last_cell_adds_a_row() {
        let mut document = read(TABLE);

        assert_eq!(step(&mut document, &at(&[1, 1, 1]), false), at(&[1, 2, 0]));
        assert_eq!(cells(&document)[2], ["", ""]);
    }

    #[test]
    fn out_of_a_table_nothing_is_done() {
        let tab: Edit = |document, selection| step(document, selection, false);
        for edit in [
            add_row_after as Edit,
            add_column_after,
            delete_row,
            delete_column,
            delete,
            tab,
        ] {
            let mut document = read(TABLE);
            let outside = at(&[0]);
            assert_eq!(edit(&mut document, &outside), outside);
            assert_eq!(document, read(TABLE));
        }
    }
}
