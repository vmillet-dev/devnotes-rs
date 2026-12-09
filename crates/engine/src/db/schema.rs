//! ⚠️ Hand-written rather than produced by `diesel print-schema`, which would make
//! `cargo check` depend on an up-to-date database outside the repository. Adding a column
//! means editing both the migration SQL and this file.
//!
//! The `CHECK`s, the `ON DELETE CASCADE`s and the `NOCASE` collations are not modelled here:
//! Diesel obeys them without knowing them.

diesel::table! {
    spaces (id) {
        id -> Text,
        name -> Text,
        pinned -> Bool,
    }
}

diesel::table! {
    folders (id) {
        id -> Text,
        space_id -> Text,
        name -> Text,
        colour -> Text,
        created_at -> Text,
        x -> Nullable<Integer>,
        y -> Nullable<Integer>,
        w -> Nullable<Integer>,
        h -> Nullable<Integer>,
        parent_id -> Nullable<Text>,
    }
}

diesel::table! {
    notes (id) {
        id -> Text,
        space_id -> Text,
        title -> Text,
        language -> Text,
        content -> Text,
        source -> Text,
        pinned -> Bool,
        created_at -> Text,
        updated_at -> Text,
        lifecycle_kind -> Text,
        lifecycle_expires_at -> Nullable<Text>,
        deleted_at -> Nullable<Text>,
        kind -> Text,
        folder_id -> Nullable<Text>,
        priority -> Text,
    }
}

// A row only ever exists for a loose note: a filed one flows inside its zone.
diesel::table! {
    note_positions (note_id) {
        note_id -> Text,
        x -> Integer,
        y -> Integer,
    }
}

diesel::table! {
    note_tags (note_id, tag) {
        note_id -> Text,
        tag -> Text,
    }
}

// The order *is* the list: `position` is part of the key.
diesel::table! {
    note_items (note_id, position) {
        note_id -> Text,
        position -> Integer,
        text -> Text,
        done -> Bool,
    }
}

// `content` is sealed like the column it copies, or the history would undo the encryption.
diesel::table! {
    note_revisions (id) {
        id -> Text,
        note_id -> Text,
        content -> Text,
        taken_at -> Text,
    }
}

// Sealed bytes of a PNG each, beside the body: see the migration.
diesel::table! {
    drawing_pictures (note_id) {
        note_id -> Text,
        thumbnail -> Binary,
        picture -> Binary,
        light_thumbnail -> Nullable<Binary>,
        light_picture -> Nullable<Binary>,
    }
}

// Case-sensitive where `note_tags` folds case: `{{Host}}` is not `{{host}}`.
diesel::table! {
    note_placeholders (note_id, name) {
        note_id -> Text,
        name -> Text,
        value -> Text,
    }
}

// A table of their own rather than a nullable `note_id`, which would empty the
// `note_placeholders` primary key of its meaning.
diesel::table! {
    global_placeholders (name) {
        name -> Text,
        value -> Text,
    }
}

diesel::table! {
    attachments (id) {
        id -> Text,
        note_id -> Text,
        file_name -> Text,
        mime_type -> Text,
        byte_size -> BigInt,
        created_at -> Text,
    }
}

diesel::table! {
    http_collections (id) {
        id -> Text,
        name -> Text,
        settings -> Text,
        position -> Integer,
        created_at -> Text,
    }
}

diesel::table! {
    http_folders (id) {
        id -> Text,
        collection_id -> Text,
        parent_id -> Nullable<Text>,
        name -> Text,
        settings -> Text,
        position -> Integer,
        created_at -> Text,
    }
}

diesel::table! {
    http_requests (id) {
        id -> Text,
        collection_id -> Text,
        folder_id -> Nullable<Text>,
        name -> Text,
        kind -> Text,
        method -> Text,
        document -> Text,
        position -> Integer,
        created_at -> Text,
        updated_at -> Text,
    }
}

// The method and the status are in the sealed `summary`: no query reads them.
diesel::table! {
    http_history (id) {
        id -> Text,
        sent_at -> Text,
        request_id -> Nullable<Text>,
        summary -> Text,
        record -> Text,
    }
}

diesel::table! {
    http_cookies (id) {
        id -> Text,
        expires_at -> Nullable<Text>,
        cookie -> Text,
    }
}

diesel::table! {
    http_environments (id) {
        id -> Text,
        kind -> Text,
        position -> Integer,
        created_at -> Text,
        document -> Text,
    }
}

diesel::joinable!(folders -> spaces (space_id));
diesel::joinable!(notes -> spaces (space_id));
diesel::joinable!(note_positions -> notes (note_id));
diesel::joinable!(note_tags -> notes (note_id));
diesel::joinable!(note_items -> notes (note_id));
diesel::joinable!(note_revisions -> notes (note_id));
diesel::joinable!(note_placeholders -> notes (note_id));
diesel::joinable!(drawing_pictures -> notes (note_id));
diesel::joinable!(attachments -> notes (note_id));
diesel::joinable!(http_folders -> http_collections (collection_id));
diesel::joinable!(http_requests -> http_collections (collection_id));
diesel::joinable!(http_requests -> http_folders (folder_id));
diesel::joinable!(http_history -> http_requests (request_id));

diesel::allow_tables_to_appear_in_same_query!(
    spaces,
    folders,
    notes,
    note_positions,
    note_tags,
    note_items,
    note_revisions,
    note_placeholders,
    drawing_pictures,
    global_placeholders,
    attachments,
    http_collections,
    http_folders,
    http_requests,
    http_history,
    http_cookies,
    http_environments
);
