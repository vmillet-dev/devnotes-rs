use super::*;

fn titled(title: &str) -> NoteDraft {
    NoteDraft {
        title: title.to_string(),
        ..snippet("ignored")
    }
}

fn folders(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_string()).collect()
}

#[test]
fn the_first_launch_writes_its_space_its_folders_and_its_notes() {
    let mut connection = open_in_memory().unwrap();
    let samples = vec![
        sample(Some(1), titled("first")),
        sample(None, titled("loose")),
    ];

    let space = seed(
        &mut connection,
        "Welcome",
        &folders(&["Start", "Go further"]),
        samples,
        t0(),
    )
    .unwrap();

    let notes = all(&mut connection, Some(&space.id)).unwrap();
    assert_eq!(notes.len(), 2);
    assert!(notes.iter().all(|note| note.space_id == space.id));
    let filed: Vec<_> = engine::folders::store::list(&mut connection, Some(&space.id))
        .unwrap()
        .into_iter()
        .map(|folder| (folder.id, folder.name))
        .collect();
    assert_eq!(
        filed
            .iter()
            .map(|(_, name)| name.as_str())
            .collect::<Vec<_>>(),
        ["Start", "Go further"]
    );
    let first = notes.iter().find(|note| note.title == "first").unwrap();
    assert_eq!(first.folder_id.as_ref(), Some(&filed[1].0));
    let loose = notes.iter().find(|note| note.title == "loose").unwrap();
    assert_eq!(loose.folder_id, None);
}

/// The canvas orders the last edit first: the first sample is the newest.
#[test]
fn the_samples_list_in_the_order_they_were_given() {
    let mut connection = open_in_memory().unwrap();
    let samples = ["one", "two", "three"]
        .map(|title| sample(None, titled(title)))
        .to_vec();

    seed(&mut connection, "Welcome", &[], samples, t0()).unwrap();

    let titles: Vec<String> = list(&mut connection)
        .unwrap()
        .into_iter()
        .map(|note| note.title)
        .collect();
    assert_eq!(titles, ["one", "two", "three"]);
}

#[test]
fn a_sample_naming_a_folder_that_is_not_there_is_left_loose() {
    let mut connection = open_in_memory().unwrap();

    seed(
        &mut connection,
        "Welcome",
        &folders(&["Only"]),
        vec![sample(Some(7), titled("lost"))],
        t0(),
    )
    .unwrap();

    assert_eq!(list(&mut connection).unwrap()[0].folder_id, None);
}

/// A space standing without its notes reads as « already seeded » for ever.
#[test]
fn the_first_launch_is_one_write_that_leaves_nothing_when_it_fails() {
    let mut connection = open_in_memory().unwrap();
    space(&mut connection, "Welcome");

    let failed = seed(
        &mut connection,
        "Welcome",
        &folders(&["Start"]),
        vec![sample(None, titled("x"))],
        t0(),
    );

    assert!(matches!(failed, Err(StorageError::DuplicateSpaceName(_))));
    assert!(list(&mut connection).unwrap().is_empty());
    assert!(
        engine::folders::store::list(&mut connection, None)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        engine::spaces::store::list(&mut connection).unwrap().len(),
        1
    );
}
