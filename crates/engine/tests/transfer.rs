//! What an export takes from a library and what an import merges into another, on temporary
//! libraries: the file between them is the format's own tests' business.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use engine::attachments::model::Attachment;
use engine::attachments::{sealed, store as attachments};
use engine::db::{Library, open, open_in_memory, test_vault};
use engine::folders::model::Folder;
use engine::folders::store as folders;
use engine::notes::language::Language;
use engine::notes::model::{Note, NoteDraft};
use engine::notes::store as notes;
use engine::transfer::bundle::{collect, count, merge, of, space_names};
use engine::transfer::file::{self, Payload};
use engine::transfer::model::{Bundle, ExportScope, FORMAT_VERSION, ImportReport, IncomingBundle};

mod common;
use common::{snippet, space, t0, t1};

fn note_in(connection: &mut Library, space_id: &str, folder_id: Option<&str>, title: &str) -> Note {
    let draft = NoteDraft {
        title: title.to_string(),
        folder_id: folder_id.map(str::to_string),
        ..snippet(space_id)
    };
    notes::create(connection, draft, t0()).unwrap()
}

fn folder_in(connection: &mut Library, space_id: &str, parent: Option<&str>, name: &str) -> String {
    folders::create(connection, space_id, parent, name, t0())
        .unwrap()
        .id
}

fn titles(notes: &[Note]) -> Vec<&str> {
    let mut titles: Vec<&str> = notes.iter().map(|note| note.title.as_str()).collect();
    titles.sort_unstable();
    titles
}

fn names<T>(items: &[T], name: impl Fn(&T) -> &str) -> Vec<String> {
    let mut names: Vec<String> = items.iter().map(|item| name(item).to_string()).collect();
    names.sort();
    names
}

/// The bundle as it left, merged into `connection`, with nothing to say about its values.
fn import(connection: &mut Library, bundle: Bundle) -> ImportReport {
    let incoming = IncomingBundle {
        bundle,
        degraded: BTreeSet::new(),
    };
    let nowhere = tempfile::tempdir().unwrap();
    merge(connection, incoming, &mut Payload::Empty, nowhere.path()).unwrap()
}

fn sent_folder(id: &str, space_id: &str, parent: Option<&str>, name: &str) -> Folder {
    Folder {
        id: id.to_string(),
        space_id: space_id.to_string(),
        name: name.to_string(),
        colour: engine::folders::model::FolderColour::Blue,
        created_at: t0(),
        parent_id: parent.map(str::to_string),
    }
}

/// A bundle sent from elsewhere: one space, these folders, these notes.
fn sent(folders: Vec<Folder>, notes: Vec<Note>) -> Bundle {
    let mut library = open_in_memory().unwrap();
    let work = space(&mut library, "Work");
    let mut bundle = collect(&mut library, Vec::new()).unwrap();
    bundle.spaces = engine::spaces::store::list(&mut library).unwrap();
    bundle.folders = folders;
    bundle.notes = notes
        .into_iter()
        .map(|note| Note {
            space_id: work.clone(),
            ..note
        })
        .collect();
    bundle
}

fn sent_note(id: &str, folder_id: Option<&str>) -> Note {
    let mut library = open_in_memory().unwrap();
    let work = space(&mut library, "Elsewhere");
    let made = note_in(&mut library, &work, None, id);
    Note {
        id: id.to_string(),
        folder_id: folder_id.map(str::to_string),
        ..made
    }
}

fn the_space(bundle: &Bundle) -> String {
    bundle.spaces[0].id.clone()
}

fn folder_paths(connection: &mut Library) -> Vec<String> {
    let all = folders::list(connection, None).unwrap();
    let by_id: BTreeMap<&str, &Folder> = all
        .iter()
        .map(|folder| (folder.id.as_str(), folder))
        .collect();
    let mut paths: Vec<String> = all
        .iter()
        .map(|folder| {
            let mut path = vec![folder.name.clone()];
            let mut parent = folder.parent_id.as_deref();
            while let Some(id) = parent {
                path.push(by_id[id].name.clone());
                parent = by_id[id].parent_id.as_deref();
            }
            path.reverse();
            path.join("/")
        })
        .collect();
    paths.sort();
    paths
}

#[test]
fn an_export_counts_the_live_notes_its_scope_covers() {
    let mut library = open_in_memory().unwrap();
    let work = space(&mut library, "Work");
    let home = space(&mut library, "Home");
    let kept = note_in(&mut library, &work, None, "Kept").id;
    note_in(&mut library, &home, None, "Home");
    let trashed = note_in(&mut library, &work, None, "Trashed").id;
    notes::trash::trash(&mut library, &trashed, t1()).unwrap();
    let cases = [
        (ExportScope::Library, 2),
        (ExportScope::Space { space_id: work }, 1),
        (
            ExportScope::Notes {
                ids: vec![kept, trashed, "missing".to_string()],
            },
            1,
        ),
    ];

    for (scope, counted) in cases {
        assert_eq!(count(&mut library, &scope).unwrap(), counted, "{scope:?}");
    }
}

/// Exporting one space must not recreate the whole tree, nor a folder without its parents.
#[test]
fn an_export_carries_its_notes_their_spaces_and_the_folders_they_sit_in_with_their_parents() {
    let mut library = open_in_memory().unwrap();
    let work = space(&mut library, "Work");
    space(&mut library, "Home");
    let infra = folder_in(&mut library, &work, None, "Infra");
    let perf = folder_in(&mut library, &work, Some(&infra), "Perf");
    folder_in(&mut library, &work, Some(&infra), "Docs");
    folder_in(&mut library, &work, None, "Empty");
    note_in(&mut library, &work, Some(&perf), "Filed");
    note_in(&mut library, &work, None, "Loose");
    let trashed = note_in(&mut library, &work, None, "Trashed").id;
    notes::trash::trash(&mut library, &trashed, t1()).unwrap();

    let bundle = of(&mut library, &ExportScope::Space { space_id: work }).unwrap();

    assert_eq!(bundle.version, FORMAT_VERSION);
    assert_eq!(titles(&bundle.notes), ["Filed", "Loose"]);
    assert_eq!(names(&bundle.spaces, |space| &space.name), ["Work"]);
    assert_eq!(
        names(&bundle.folders, |folder| &folder.name),
        ["Infra", "Perf"]
    );
}

#[test]
fn an_export_of_a_selection_carries_those_notes_and_their_attachments_alone() {
    let mut library = open_in_memory().unwrap();
    let work = space(&mut library, "Work");
    let chosen = note_in(&mut library, &work, None, "Chosen").id;
    let left = note_in(&mut library, &work, None, "Left").id;
    for (id, note_id) in [("a-1", &chosen), ("a-2", &left)] {
        let record = Attachment {
            id: id.to_string(),
            note_id: note_id.clone(),
            file_name: "x.png".to_string(),
            mime_type: "image/png".to_string(),
            byte_size: 3,
            created_at: t0(),
        };
        let (db, vault) = library.split();
        attachments::create(db, vault, &record).unwrap();
    }

    let bundle = of(&mut library, &ExportScope::Notes { ids: vec![chosen] }).unwrap();

    assert_eq!(titles(&bundle.notes), ["Chosen"]);
    assert_eq!(names(&bundle.attachments, |record| &record.id), ["a-1"]);
}

/// Merge, never replace: a space matches by name, case aside, and is created when absent.
#[test]
fn an_import_matches_spaces_by_name_and_creates_the_others() {
    let mut source = open_in_memory().unwrap();
    let work = space(&mut source, "work");
    let home = space(&mut source, "Home");
    note_in(&mut source, &work, None, "In work");
    note_in(&mut source, &home, None, "In home");
    let bundle = of(&mut source, &ExportScope::Library).unwrap();
    let mut destination = open_in_memory().unwrap();
    space(&mut destination, "Work");

    let report = import(&mut destination, bundle);

    assert_eq!((report.spaces_created, report.notes_imported), (1, 2));
    let spaces = engine::spaces::store::list(&mut destination).unwrap();
    assert_eq!(names(&spaces, |space| &space.name), ["Home", "Work"]);
}

/// Importing a file twice duplicates nothing: a note whose id is taken is counted and skipped.
#[test]
fn an_import_replayed_skips_every_note_already_there() {
    let mut source = open_in_memory().unwrap();
    let work = space(&mut source, "Work");
    note_in(&mut source, &work, None, "Once");
    let bundle = of(&mut source, &ExportScope::Library).unwrap();
    let mut destination = open_in_memory().unwrap();
    import(&mut destination, bundle.clone());

    let again = import(&mut destination, bundle);

    assert_eq!((again.notes_imported, again.notes_skipped), (0, 1));
    assert_eq!(notes::all(&mut destination, None).unwrap().len(), 1);
}

/// A file cut by hand: inventing a space would file the note out of sight.
#[test]
fn a_note_whose_space_the_file_does_not_carry_is_skipped() {
    let mut bundle = sent(Vec::new(), vec![sent_note("orphan", None)]);
    bundle.spaces.clear();
    let mut destination = open_in_memory().unwrap();

    let report = import(&mut destination, bundle);

    assert_eq!((report.notes_imported, report.notes_skipped), (0, 1));
}

/// Matched by name under the same parent — a "Perf" at the top is not the one under "Infra" —
/// parents first, whatever order the file wrote them in.
#[test]
fn an_import_matches_folders_under_their_parent_and_creates_the_rest_in_order() {
    let mut destination = open_in_memory().unwrap();
    let work = space(&mut destination, "Work");
    let infra = folder_in(&mut destination, &work, None, "Infra");
    folder_in(&mut destination, &work, None, "Perf");
    let mut bundle = sent(Vec::new(), Vec::new());
    let from = the_space(&bundle);
    bundle.folders = vec![
        sent_folder("deep", &from, Some("perf"), "Deep"),
        sent_folder("perf", &from, Some("infra"), "Perf"),
        sent_folder("infra", &from, None, "INFRA"),
    ];
    bundle.notes = vec![Note {
        space_id: from,
        ..sent_note("filed", Some("deep"))
    }];

    let report = import(&mut destination, bundle);

    assert_eq!(report.folders_created, 2);
    assert_eq!(
        folder_paths(&mut destination),
        ["Infra", "Infra/Perf", "Infra/Perf/Deep", "Perf"]
    );
    let filed = notes::get(&mut destination, "filed").unwrap();
    let deep = folders::list(&mut destination, None)
        .unwrap()
        .into_iter()
        .find(|folder| folder.name == "Deep")
        .unwrap();
    assert_eq!(filed.folder_id, Some(deep.id));
    assert_ne!(filed.folder_id.as_deref(), Some(infra.as_str()));
}

/// Two spaces may both hold an "Infra": the match is per space; a second import creates none.
#[test]
fn a_folder_is_matched_inside_its_own_space_and_once() {
    let mut destination = open_in_memory().unwrap();
    let home = space(&mut destination, "Home");
    folder_in(&mut destination, &home, None, "Infra");
    let mut bundle = sent(Vec::new(), Vec::new());
    let from = the_space(&bundle);
    bundle.folders = vec![sent_folder("infra", &from, None, "Infra")];

    let first = import(&mut destination, bundle.clone());
    let again = import(&mut destination, bundle);

    assert_eq!((first.folders_created, again.folders_created), (1, 0));
    assert_eq!(folder_paths(&mut destination), ["Infra", "Infra"]);
}

/// A parent the file does not carry, or a cycle, degrades to the top rather than failing.
#[test]
fn a_folder_whose_parent_cannot_be_placed_lands_at_the_top() {
    let mut destination = open_in_memory().unwrap();
    let mut bundle = sent(Vec::new(), Vec::new());
    let from = the_space(&bundle);
    bundle.folders = vec![
        sent_folder("lost", &from, Some("not-carried"), "Lost"),
        sent_folder("x", &from, Some("y"), "X"),
        sent_folder("y", &from, Some("x"), "Y"),
    ];

    import(&mut destination, bundle);

    assert_eq!(folder_paths(&mut destination), ["Lost", "X", "X/Y"]);
}

/// Folders nest at most eight deep: what a file holds past that comes up to the top.
#[test]
fn a_tree_deeper_than_folders_nest_brings_its_last_level_up_to_the_top() {
    let mut destination = open_in_memory().unwrap();
    let mut bundle = sent(Vec::new(), Vec::new());
    let from = the_space(&bundle);
    let levels = engine::folders::model::MAX_DEPTH + 1;
    bundle.folders = (0..levels)
        .map(|level| {
            let parent = level.checked_sub(1).map(|up| format!("f{up}"));
            sent_folder(
                &format!("f{level}"),
                &from,
                parent.as_deref(),
                &format!("F{level}"),
            )
        })
        .collect();

    let report = import(&mut destination, bundle);

    assert_eq!(report.folders_created, u32::try_from(levels).unwrap());
    let paths = folder_paths(&mut destination);
    assert!(paths.contains(&format!("F{}", levels - 1)), "{paths:?}");
}

/// The id is the sending library's: a dangling one would fail the foreign key and the import.
#[test]
fn a_note_in_a_folder_the_file_does_not_carry_comes_in_loose() {
    let mut destination = open_in_memory().unwrap();
    let bundle = sent(Vec::new(), vec![sent_note("filed", Some("not-carried"))]);

    let report = import(&mut destination, bundle);

    assert_eq!(report.notes_imported, 1);
    assert_eq!(
        notes::get(&mut destination, "filed").unwrap().folder_id,
        None
    );
}

/// Only what came in: re-importing must not keep reporting the same loss.
#[test]
fn a_note_brought_down_to_a_default_is_counted_once_it_has_come_in() {
    let mut destination = open_in_memory().unwrap();
    let bundle = sent(Vec::new(), vec![sent_note("newer", None)]);
    let degraded = BTreeSet::from(["newer".to_string()]);
    let nowhere = tempfile::tempdir().unwrap();
    let incoming = |bundle: Bundle| IncomingBundle {
        bundle,
        degraded: degraded.clone(),
    };

    let first = merge(
        &mut destination,
        incoming(bundle.clone()),
        &mut Payload::Empty,
        nowhere.path(),
    )
    .unwrap();
    let again = merge(
        &mut destination,
        incoming(bundle),
        &mut Payload::Empty,
        nowhere.path(),
    )
    .unwrap();

    assert_eq!((first.notes_degraded, again.notes_degraded), (1, 0));
}

/// A note arrives as the store would have written it.
#[test]
fn an_imported_note_is_normalized_on_the_way_in() {
    let mut destination = open_in_memory().unwrap();
    let raw = Note {
        tags: vec!["#Ops".to_string(), "ops".to_string(), " ".to_string()],
        language: Language::Txt,
        ..sent_note("tagged", None)
    };

    import(&mut destination, sent(Vec::new(), vec![raw]));

    assert_eq!(
        notes::get(&mut destination, "tagged").unwrap().tags,
        ["Ops"]
    );
}

/// Revisions would multiply the file by their cap: a note leaves without its history.
#[test]
fn an_export_carries_the_current_body_and_none_of_the_ones_it_replaced() {
    let mut library = open_in_memory().unwrap();
    let work = space(&mut library, "Work");
    let draft = NoteDraft {
        content: "select 1".to_string(),
        ..snippet(&work)
    };
    let id = notes::create(&mut library, draft, t0()).unwrap().id;
    let patch = engine::notes::model::NotePatch {
        content: Some("select 2".to_string()),
        ..Default::default()
    };
    notes::update(&mut library, &id, &patch, t1()).unwrap();

    let bundle = of(&mut library, &ExportScope::Library).unwrap();

    let written = serde_json::to_string(&bundle).unwrap();
    assert!(written.contains("select 2") && !written.contains("select 1"));
}

#[test]
fn every_space_is_named_by_its_id_for_a_shared_note_s_breadcrumb() {
    let mut library = open_in_memory().unwrap();
    let work = space(&mut library, "Work");

    assert_eq!(
        space_names(&mut library).unwrap(),
        BTreeMap::from([(work, "Work".to_string())])
    );
}

/// Two libraries on disk, an attachment in the first one, sent through a real file.
struct Shipment {
    _scratch: tempfile::TempDir,
    destination: Library,
    attachments: PathBuf,
    read: Option<(IncomingBundle, Payload)>,
}

fn shipment(passphrase: Option<&str>, file_present: bool) -> Shipment {
    let scratch = tempfile::tempdir().unwrap();
    let library_at = |name: &str| -> (Library, PathBuf) {
        let folder = scratch.path().join(name);
        std::fs::create_dir_all(&folder).unwrap();
        let library = open(&folder.join("notes.db"), test_vault().unwrap()).unwrap();
        let attachments = engine::attachments::files::directory(&library);
        std::fs::create_dir_all(&attachments).unwrap();
        (library, attachments)
    };
    let (mut source, source_files) = library_at("source");
    let work = space(&mut source, "Work");
    let note = note_in(&mut source, &work, None, "With a picture").id;
    let record = Attachment {
        id: "a-1".to_string(),
        note_id: note,
        file_name: "shot.png".to_string(),
        mime_type: "image/png".to_string(),
        byte_size: 999,
        created_at: DateTime::<Utc>::UNIX_EPOCH,
    };
    let (db, vault) = source.split();
    attachments::create(db, vault, &record).unwrap();
    if file_present {
        sealed::write_sealed(vault, &source_files.join(record.stored_name()), b"pixels").unwrap();
    }
    let bundle = of(&mut source, &ExportScope::Library).unwrap();
    let export = scratch
        .path()
        .join("notes.devnotes")
        .to_string_lossy()
        .to_string();
    file::write(
        &export,
        &bundle,
        &source_files,
        &source.shared_vault(),
        passphrase,
    )
    .unwrap();
    let (destination, attachments) = library_at("destination");
    let read = file::read(&export, passphrase).unwrap();
    Shipment {
        _scratch: scratch,
        destination,
        attachments,
        read: Some(read),
    }
}

fn land(shipment: &mut Shipment) -> ImportReport {
    let (incoming, mut payload) = shipment.read.take().unwrap();
    merge(
        &mut shipment.destination,
        incoming,
        &mut payload,
        &shipment.attachments,
    )
    .unwrap()
}

fn files_in(directory: &Path) -> usize {
    std::fs::read_dir(directory).unwrap().count()
}

/// Its bytes sealed beside the new library under a new id, its size what actually arrived.
#[test]
fn an_attachment_comes_in_with_its_note_under_a_new_id() {
    for passphrase in [None, Some("export phrase")] {
        let mut shipment = shipment(passphrase, true);

        let report = land(&mut shipment);

        assert_eq!(
            (report.attachments_imported, report.attachments_missing),
            (1, 0)
        );
        let note = notes::all(&mut shipment.destination, None).unwrap()[0]
            .id
            .clone();
        let records = attachments::list(&mut shipment.destination, &note).unwrap();
        assert_ne!(records[0].id, "a-1");
        assert_eq!(
            (records[0].file_name.as_str(), records[0].byte_size),
            ("shot.png", 6)
        );
        let (_, bytes) =
            engine::attachments::files::read_plain(&mut shipment.destination, &records[0].id)
                .unwrap();
        assert_eq!(bytes, b"pixels");
    }
}

/// The only thing that says why a thumbnail will never load.
#[test]
fn an_attachment_the_file_does_not_carry_is_counted_missing() {
    let mut shipment = shipment(None, false);

    let report = land(&mut shipment);

    assert_eq!(
        (report.attachments_imported, report.attachments_missing),
        (0, 1)
    );
    assert_eq!(files_in(&shipment.attachments), 0);
}

/// Re-importing adds nothing: only the attachments of notes that arrived come in.
#[test]
fn an_attachment_of_a_note_already_there_is_not_brought_in_again() {
    let mut shipment = shipment(None, true);
    let bundle = shipment.read.as_ref().unwrap().0.bundle.clone();
    land(&mut shipment);
    let nowhere = tempfile::tempdir().unwrap();

    let again = merge(
        &mut shipment.destination,
        IncomingBundle {
            bundle,
            degraded: BTreeSet::new(),
        },
        &mut Payload::Empty,
        nowhere.path(),
    )
    .unwrap();

    assert_eq!(
        (again.attachments_imported, again.attachments_missing),
        (0, 0)
    );
    assert_eq!(files_in(&shipment.attachments), 1);
}
