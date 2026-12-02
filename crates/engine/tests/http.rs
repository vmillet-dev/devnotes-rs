//! The HTTP collections as data: a tree of collections, folders and requests, sealed, ordered
//! under each parent, moved, copied and deleted with what they hold.

use diesel::prelude::*;
use engine::db::schema::{http_folders, http_requests};
use engine::db::{Library, open_in_memory};
use engine::error::StorageError;
use engine::http::model::{
    ContainerSettings, HttpItem, HttpItemKind, HttpMethod, HttpNode, HttpPlace, HttpRequestDraft,
    HttpRequestPatch, HttpTree, KeyValue, RequestAuth, RequestDocument, RequestKind,
};
use engine::http::{search, store};

mod common;
use common::{t0, t1};

fn collection(connection: &mut Library, name: &str) -> String {
    store::create_collection(connection, name, t0()).unwrap().id
}

fn folder(
    connection: &mut Library,
    collection_id: &str,
    parent: Option<&str>,
    name: &str,
) -> String {
    store::create_folder(connection, collection_id, parent, name, t0())
        .unwrap()
        .id
}

fn draft(collection_id: &str, folder_id: Option<&str>, name: &str) -> HttpRequestDraft {
    HttpRequestDraft {
        collection_id: collection_id.to_string(),
        folder_id: folder_id.map(str::to_string),
        name: name.to_string(),
        kind: RequestKind::Graphql,
        method: HttpMethod::Patch,
        document: RequestDocument {
            url: format!("https://api.exemple.fr/{name}"),
            ..RequestDocument::default()
        },
    }
}

fn request(
    connection: &mut Library,
    collection_id: &str,
    folder_id: Option<&str>,
    name: &str,
) -> String {
    store::create_request(
        connection,
        &draft(collection_id, folder_id, name),
        name,
        t0(),
    )
    .unwrap()
    .id
}

fn item(kind: HttpItemKind, id: &str) -> HttpItem {
    HttpItem {
        kind,
        id: id.to_string(),
    }
}

fn place(collection_id: &str, folder_id: Option<&str>, index: u32) -> HttpPlace {
    HttpPlace {
        collection_id: collection_id.to_string(),
        folder_id: folder_id.map(str::to_string),
        index,
    }
}

/// The tree as names, a folder's children in brackets: `API[Auth[Login] Factures]`.
fn outline(tree: &HttpTree) -> Vec<String> {
    fn nodes(children: &[HttpNode]) -> String {
        children
            .iter()
            .map(|node| match node {
                HttpNode::Folder { folder, children } => {
                    format!("{}[{}]", folder.name, nodes(children))
                }
                HttpNode::Request { request } => request.name.clone(),
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
    tree.collections
        .iter()
        .map(|node| format!("{}[{}]", node.collection.name, nodes(&node.children)))
        .collect()
}

fn read(connection: &mut Library) -> Vec<String> {
    outline(&store::tree(connection).unwrap())
}

fn invalid<T>(answer: &Result<T, StorageError>) -> bool {
    matches!(answer, Err(StorageError::Invalid(_)))
}

fn not_found<T>(answer: &Result<T, StorageError>) -> bool {
    matches!(answer, Err(StorageError::HttpItemNotFound(_)))
}

/// Collections in the order they were made; under each parent, folders and requests by rank,
/// a folder before a request of the same rank; a new one last.
#[test]
fn a_collection_reads_back_as_a_tree_in_the_order_things_were_made() {
    let mut library = open_in_memory().unwrap();
    let api = collection(&mut library, "API");
    collection(&mut library, "Admin");
    let auth = folder(&mut library, &api, None, "Auth");
    request(&mut library, &api, Some(&auth), "Login");
    request(&mut library, &api, None, "Health");
    folder(&mut library, &api, Some(&auth), "Tokens");

    assert_eq!(
        read(&mut library),
        ["API[Auth[Login Tokens[]] Health]", "Admin[]"]
    );
}

/// A request is created where its draft says, read back whole, its kind and method as chosen.
#[test]
fn a_request_is_created_where_its_draft_says_and_reads_back_whole() {
    let mut library = open_in_memory().unwrap();
    let api = collection(&mut library, "API");
    let auth = folder(&mut library, &api, None, "Auth");

    let created = store::create_request(
        &mut library,
        &draft(&api, Some(&auth), "Login"),
        "Login",
        t0(),
    )
    .unwrap();

    let read = store::get_request(&mut library, &created.id).unwrap();
    assert_eq!(read, created);
    assert_eq!(
        (read.folder_id.as_deref(), read.kind, read.method),
        (Some(auth.as_str()), RequestKind::Graphql, HttpMethod::Patch)
    );
    assert_eq!((read.created_at, read.updated_at), (t0(), t0()));
    assert_eq!(read.document.url, "https://api.exemple.fr/Login");
}

/// A folder of another collection, or one not there, is refused before anything is written.
#[test]
fn a_request_or_folder_is_refused_a_parent_of_another_collection() {
    let mut library = open_in_memory().unwrap();
    let api = collection(&mut library, "API");
    let other = collection(&mut library, "Other");
    let elsewhere = folder(&mut library, &other, None, "Elsewhere");

    assert!(invalid(&store::create_request(
        &mut library,
        &draft(&api, Some(&elsewhere), "Lost"),
        "Lost",
        t0()
    )));
    assert!(invalid(&store::create_folder(
        &mut library,
        &api,
        Some(&elsewhere),
        "Lost",
        t0()
    )));
    assert!(not_found(&store::create_folder(
        &mut library,
        "missing",
        None,
        "Lost",
        t0()
    )));
    assert!(not_found(&store::create_request(
        &mut library,
        &draft(&api, Some("missing"), "Lost"),
        "Lost",
        t0()
    )));
    assert_eq!(read(&mut library), ["API[]", "Other[Elsewhere[]]"]);
}

/// Saved into a new collection, a request is at its root; into a new folder, under the place
/// the draft names. Refused, it leaves nothing made for it.
#[test]
fn a_request_s_first_save_makes_its_collection_or_folder_with_it() {
    let mut library = open_in_memory().unwrap();
    let api = collection(&mut library, "API");
    let auth = folder(&mut library, &api, None, "Auth");
    let other = collection(&mut library, "Other");
    let elsewhere = folder(&mut library, &other, None, "Elsewhere");

    store::create_request_in(
        &mut library,
        &draft(&api, Some(&auth), "Root"),
        "Root",
        Some("New"),
        None,
        t0(),
    )
    .unwrap();
    store::create_request_in(
        &mut library,
        &draft(&api, Some(&auth), "Deep"),
        "Deep",
        None,
        Some("Tokens"),
        t0(),
    )
    .unwrap();
    store::create_request_in(
        &mut library,
        &draft(&api, None, "Both"),
        "Both",
        Some("Fresh"),
        Some("Inside"),
        t0(),
    )
    .unwrap();
    let refused = store::create_request_in(
        &mut library,
        &draft(&api, Some(&elsewhere), "Lost"),
        "Lost",
        None,
        Some("Never"),
        t0(),
    );

    assert!(invalid(&refused));
    assert_eq!(
        read(&mut library),
        [
            "API[Auth[Tokens[Deep]]]",
            "Other[Elsewhere[]]",
            "New[Root]",
            "Fresh[Inside[Both]]"
        ]
    );
}

/// What the patch leaves out is untouched; the name apart; the instant moves.
#[test]
fn a_saved_request_keeps_what_the_patch_left_out_and_moves_its_instant() {
    let mut library = open_in_memory().unwrap();
    let api = collection(&mut library, "API");
    let id = request(&mut library, &api, None, "Login");
    let document = RequestDocument {
        url: "https://api.exemple.fr/v2/login".to_string(),
        ..RequestDocument::default()
    };

    let renamed = store::save_request(
        &mut library,
        &id,
        &HttpRequestPatch::default(),
        Some("Sign in"),
        t1(),
    )
    .unwrap();
    let saved = store::save_request(
        &mut library,
        &id,
        &HttpRequestPatch {
            method: Some(HttpMethod::Post),
            document: Some(document.clone()),
            ..HttpRequestPatch::default()
        },
        None,
        t1(),
    )
    .unwrap();

    assert_eq!(
        (renamed.name.as_str(), renamed.method, renamed.updated_at),
        ("Sign in", HttpMethod::Patch, t1())
    );
    assert_eq!(renamed.document.url, "https://api.exemple.fr/Login");
    assert_eq!(
        (saved.name.as_str(), saved.method, saved.document),
        ("Sign in", HttpMethod::Post, document)
    );
    assert_eq!(saved.created_at, t0());
    assert!(not_found(&store::save_request(
        &mut library,
        "missing",
        &HttpRequestPatch::default(),
        None,
        t1()
    )));
    assert!(not_found(&store::get_request(&mut library, "missing")));
}

/// Each kind renamed in place; one not there named.
#[test]
fn a_collection_a_folder_or_a_request_is_renamed() {
    let mut library = open_in_memory().unwrap();
    let api = collection(&mut library, "API");
    let auth = folder(&mut library, &api, None, "Auth");
    let login = request(&mut library, &api, Some(&auth), "Login");

    store::rename(
        &mut library,
        &item(HttpItemKind::Collection, &api),
        "Payments",
    )
    .unwrap();
    store::rename(&mut library, &item(HttpItemKind::Folder, &auth), "Security").unwrap();
    store::rename(
        &mut library,
        &item(HttpItemKind::Request, &login),
        "Sign in",
    )
    .unwrap();

    assert_eq!(read(&mut library), ["Payments[Security[Sign in]]"]);
    for kind in [
        HttpItemKind::Collection,
        HttpItemKind::Folder,
        HttpItemKind::Request,
    ] {
        assert!(
            not_found(&store::rename(&mut library, &item(kind, "missing"), "x")),
            "{kind:?}"
        );
    }
}

/// What goes with an item is said first — a collection's folders and requests, a folder's
/// folders below and every request among them — then taken with it.
#[test]
fn a_deletion_says_first_what_goes_with_it_then_takes_it() {
    let mut library = open_in_memory().unwrap();
    let api = collection(&mut library, "API");
    let auth = folder(&mut library, &api, None, "Auth");
    let tokens = folder(&mut library, &api, Some(&auth), "Tokens");
    request(&mut library, &api, Some(&auth), "Login");
    let refresh = request(&mut library, &api, Some(&tokens), "Refresh");
    request(&mut library, &api, None, "Health");
    let other = collection(&mut library, "Other");

    let of_collection =
        store::contents(&mut library, &item(HttpItemKind::Collection, &api)).unwrap();
    let of_folder = store::contents(&mut library, &item(HttpItemKind::Folder, &auth)).unwrap();
    let of_request = store::contents(&mut library, &item(HttpItemKind::Request, &refresh)).unwrap();
    assert_eq!((of_collection.folders, of_collection.requests), (2, 3));
    assert_eq!((of_folder.folders, of_folder.requests), (1, 2));
    assert_eq!((of_request.folders, of_request.requests), (0, 0));

    store::delete(&mut library, &item(HttpItemKind::Folder, &auth)).unwrap();
    assert_eq!(read(&mut library), ["API[Health]", "Other[]"]);
    assert!(not_found(&store::get_request(&mut library, &refresh)));
    store::delete(&mut library, &item(HttpItemKind::Collection, &other)).unwrap();
    for kind in [
        HttpItemKind::Collection,
        HttpItemKind::Folder,
        HttpItemKind::Request,
    ] {
        assert!(
            not_found(&store::delete(&mut library, &item(kind, "missing"))),
            "{kind:?}"
        );
        assert!(
            not_found(&store::contents(&mut library, &item(kind, "missing"))),
            "{kind:?}"
        );
    }
}

/// Into a folder at its rank, the rest closing up behind; to another rank under its own
/// parent; a rank past the end is the end.
#[test]
fn a_request_moves_to_its_rank_and_the_rest_close_up() {
    let mut library = open_in_memory().unwrap();
    let api = collection(&mut library, "API");
    let auth = folder(&mut library, &api, None, "Auth");
    let a = request(&mut library, &api, None, "A");
    request(&mut library, &api, None, "B");
    request(&mut library, &api, Some(&auth), "In");

    store::move_item(
        &mut library,
        &item(HttpItemKind::Request, &a),
        &place(&api, Some(&auth), 0),
    )
    .unwrap();
    assert_eq!(read(&mut library), ["API[Auth[A In] B]"]);
    store::move_item(
        &mut library,
        &item(HttpItemKind::Request, &a),
        &place(&api, Some(&auth), 99),
    )
    .unwrap();
    assert_eq!(read(&mut library), ["API[Auth[In A] B]"]);
    store::move_item(
        &mut library,
        &item(HttpItemKind::Request, &a),
        &place(&api, None, 0),
    )
    .unwrap();
    assert_eq!(read(&mut library), ["API[A Auth[In] B]"]);
    store::move_item(
        &mut library,
        &item(HttpItemKind::Request, &a),
        &place(&api, Some(&auth), 0),
    )
    .unwrap();
    let tree = store::tree(&mut library).unwrap();
    let ranks: Vec<u32> = tree.collections[0]
        .children
        .iter()
        .map(|node| match node {
            HttpNode::Folder { folder, .. } => folder.position,
            HttpNode::Request { request } => request.position,
        })
        .collect();
    assert_eq!(ranks, [0, 1], "the place left closes up");
}

/// A folder takes everything below it, into another collection if need be; it cannot move
/// into itself or below itself, a collection is reordered rather than moved, and a folder of
/// another collection is no place.
#[test]
fn a_folder_moves_with_what_it_holds_but_never_into_itself() {
    let mut library = open_in_memory().unwrap();
    let api = collection(&mut library, "API");
    let other = collection(&mut library, "Other");
    let auth = folder(&mut library, &api, None, "Auth");
    let tokens = folder(&mut library, &api, Some(&auth), "Tokens");
    let refresh = request(&mut library, &api, Some(&tokens), "Refresh");
    let foreign = folder(&mut library, &other, None, "Foreign");

    for (target, index) in [(&auth, 0), (&tokens, 0)] {
        assert!(invalid(&store::move_item(
            &mut library,
            &item(HttpItemKind::Folder, &auth),
            &place(&api, Some(target), index)
        )));
    }
    assert!(invalid(&store::move_item(
        &mut library,
        &item(HttpItemKind::Collection, &api),
        &place(&other, None, 0)
    )));
    assert!(invalid(&store::move_item(
        &mut library,
        &item(HttpItemKind::Folder, &auth),
        &place(&api, Some(&foreign), 0)
    )));
    store::move_item(
        &mut library,
        &item(HttpItemKind::Folder, &auth),
        &place(&other, Some(&foreign), 0),
    )
    .unwrap();

    assert_eq!(
        read(&mut library),
        ["API[]", "Other[Foreign[Auth[Tokens[Refresh]]]]"]
    );
    assert_eq!(
        store::get_request(&mut library, &refresh)
            .unwrap()
            .collection_id,
        other
    );
    assert_eq!(
        store::contents(&mut library, &item(HttpItemKind::Collection, &other))
            .unwrap()
            .requests,
        1
    );
}

/// To its rank among the collections; a rank past the end is the end.
#[test]
fn collections_are_reordered_and_a_rank_past_the_end_is_the_end() {
    let mut library = open_in_memory().unwrap();
    let a = collection(&mut library, "A");
    collection(&mut library, "B");
    let c = collection(&mut library, "C");

    store::reorder_collection(&mut library, &c, 0).unwrap();
    store::reorder_collection(&mut library, &a, 99).unwrap();

    assert_eq!(read(&mut library), ["C[]", "B[]", "A[]"]);
    assert!(not_found(&store::reorder_collection(
        &mut library,
        "missing",
        0
    )));
}

/// Right after its original, under the name given, with everything it held: a request its
/// document, kind and method; a folder or a collection all below it, settings included.
#[test]
fn a_copy_sits_after_its_original_with_everything_it_held() {
    let mut library = open_in_memory().unwrap();
    let api = collection(&mut library, "API");
    let auth = folder(&mut library, &api, None, "Auth");
    let login = request(&mut library, &api, Some(&auth), "Login");
    request(&mut library, &api, None, "Health");
    collection(&mut library, "Last");
    let settings = ContainerSettings {
        auth: RequestAuth::Bearer {
            token: "{{token}}".to_string(),
        },
        ..ContainerSettings::default()
    };
    store::save_settings(&mut library, &item(HttpItemKind::Folder, &auth), &settings).unwrap();
    store::save_settings(
        &mut library,
        &item(HttpItemKind::Collection, &api),
        &settings,
    )
    .unwrap();

    let request_copy = store::duplicate(
        &mut library,
        &item(HttpItemKind::Request, &login),
        "Login 2",
        t1(),
    )
    .unwrap();
    let folder_copy = store::duplicate(
        &mut library,
        &item(HttpItemKind::Folder, &auth),
        "Auth 2",
        t1(),
    )
    .unwrap();
    let collection_copy = store::duplicate(
        &mut library,
        &item(HttpItemKind::Collection, &api),
        "API 2",
        t1(),
    )
    .unwrap();

    assert_eq!(
        read(&mut library),
        [
            "API[Auth[Login Login 2] Auth 2[Login Login 2] Health]",
            "API 2[Auth[Login Login 2] Auth 2[Login Login 2] Health]",
            "Last[]"
        ]
    );
    let copied = store::get_request(&mut library, &request_copy.id).unwrap();
    let original = store::get_request(&mut library, &login).unwrap();
    assert_eq!(
        (copied.document, copied.kind, copied.method),
        (original.document, original.kind, original.method)
    );
    assert_eq!((copied.created_at, copied.updated_at), (t1(), t1()));
    assert_eq!(
        store::settings(&mut library, &folder_copy).unwrap(),
        settings
    );
    assert_eq!(
        store::settings(&mut library, &collection_copy).unwrap(),
        settings
    );
    assert!(not_found(&store::duplicate(
        &mut library,
        &item(HttpItemKind::Request, "missing"),
        "x",
        t1()
    )));
}

/// A collection's or a folder's own, read back as saved; a request has none of its own.
#[test]
fn a_collection_or_a_folder_keeps_settings_and_a_request_has_none() {
    let mut library = open_in_memory().unwrap();
    let api = collection(&mut library, "API");
    let login = request(&mut library, &api, None, "Login");
    let settings = ContainerSettings {
        headers: vec![KeyValue {
            key: "X-Tenant".to_string(),
            value: "acme".to_string(),
            ..KeyValue::default()
        }],
        ..ContainerSettings::default()
    };

    assert_eq!(
        store::settings(&mut library, &item(HttpItemKind::Collection, &api)).unwrap(),
        ContainerSettings::default()
    );
    store::save_settings(
        &mut library,
        &item(HttpItemKind::Collection, &api),
        &settings,
    )
    .unwrap();

    assert_eq!(
        store::settings(&mut library, &item(HttpItemKind::Collection, &api)).unwrap(),
        settings
    );
    assert!(invalid(&store::settings(
        &mut library,
        &item(HttpItemKind::Request, &login)
    )));
    assert!(invalid(&store::save_settings(
        &mut library,
        &item(HttpItemKind::Request, &login),
        &settings
    )));
    assert!(not_found(&store::save_settings(
        &mut library,
        &item(HttpItemKind::Folder, "missing"),
        &settings
    )));
    assert!(not_found(&store::settings(
        &mut library,
        &item(HttpItemKind::Folder, "missing")
    )));
}

/// The collection, then each folder down to the request's own: the nearest auth wins and every
/// header above is handed down.
#[test]
fn a_request_inherits_from_its_collection_down_to_its_folder() {
    let mut library = open_in_memory().unwrap();
    let api = collection(&mut library, "API");
    let auth = folder(&mut library, &api, None, "Auth");
    let tokens = folder(&mut library, &api, Some(&auth), "Tokens");
    let header = |key: &str| ContainerSettings {
        headers: vec![KeyValue {
            key: key.to_string(),
            value: "1".to_string(),
            ..KeyValue::default()
        }],
        auth: RequestAuth::Bearer {
            token: key.to_string(),
        },
        ..ContainerSettings::default()
    };
    store::save_settings(
        &mut library,
        &item(HttpItemKind::Collection, &api),
        &header("X-Api"),
    )
    .unwrap();
    store::save_settings(
        &mut library,
        &item(HttpItemKind::Folder, &tokens),
        &header("X-Tokens"),
    )
    .unwrap();

    let inherited = store::inherited(&mut library, &api, Some(&tokens)).unwrap();

    let headers: Vec<(&str, &str)> = inherited
        .headers
        .iter()
        .map(|known| (known.header.key.as_str(), known.from.name.as_str()))
        .collect();
    assert_eq!(headers, [("X-Api", "API"), ("X-Tokens", "Tokens")]);
    assert_eq!(
        inherited.auth,
        RequestAuth::Bearer {
            token: "X-Tokens".to_string()
        }
    );
    let layers: Vec<&str> = inherited
        .variables
        .iter()
        .map(|layer| layer.from.as_str())
        .collect();
    assert_eq!(layers, ["Tokens", "Auth", "API"]);
    assert!(not_found(&store::inherited(&mut library, "missing", None)));
}

/// A damaged library whose folders name each other as parents: every walk up or down ends (a
/// defect once met).
#[test]
fn a_cycle_of_folders_ends_every_walk() {
    let mut library = open_in_memory().unwrap();
    let api = collection(&mut library, "API");
    let a = folder(&mut library, &api, None, "A");
    let b = folder(&mut library, &api, Some(&a), "B");
    request(&mut library, &api, Some(&b), "Inside");
    diesel::update(http_folders::table.find(&a))
        .set(http_folders::parent_id.eq(&b))
        .execute(library.db())
        .unwrap();

    let contents = store::contents(&mut library, &item(HttpItemKind::Folder, &a)).unwrap();
    let inherited = store::inherited(&mut library, &api, Some(&b)).unwrap();
    let hits = search::rank(store::search_candidates(&mut library).unwrap(), "inside");

    assert_eq!((contents.folders, contents.requests), (1, 1));
    assert_eq!(inherited.variables.len(), 3);
    assert_eq!(hits.len(), 1);
}

/// A value written by a newer version — a kind, a method — degrades to the default, and a rank
/// out of range reads as the first, rather than hiding the request.
#[test]
fn what_a_newer_version_wrote_degrades_rather_than_hides() {
    let mut library = open_in_memory().unwrap();
    let api = collection(&mut library, "API");
    request(&mut library, &api, None, "Later");
    request(&mut library, &api, None, "Odd");
    diesel::update(http_requests::table)
        .set((
            http_requests::kind.eq("grpc"),
            http_requests::method.eq("PURGE"),
        ))
        .execute(library.db())
        .unwrap();
    diesel::update(http_requests::table.filter(http_requests::position.eq(1)))
        .set(http_requests::position.eq(-5))
        .execute(library.db())
        .unwrap();

    let tree = store::tree(&mut library).unwrap();

    let odd = tree.collections[0]
        .children
        .iter()
        .find_map(|node| match node {
            HttpNode::Request { request } if request.name == "Odd" => Some(request),
            _ => None,
        })
        .unwrap();
    assert_eq!(
        (odd.kind, odd.method, odd.position),
        (RequestKind::Http, HttpMethod::Get, 0)
    );
}

/// Of one rank, a folder comes before a request.
#[test]
fn of_one_rank_a_folder_comes_before_a_request() {
    let mut library = open_in_memory().unwrap();
    let api = collection(&mut library, "API");
    request(&mut library, &api, None, "Request");
    folder(&mut library, &api, None, "Folder");
    diesel::update(http_folders::table)
        .set(http_folders::position.eq(0))
        .execute(library.db())
        .unwrap();

    assert_eq!(read(&mut library), ["API[Folder[] Request]"]);
}

/// Found by its sealed URL, and said where it is filed; a document that does not open costs the
/// request its URL, not the search.
#[test]
fn the_palette_finds_a_request_by_its_sealed_url_and_says_where_it_is_filed() {
    let mut library = open_in_memory().unwrap();
    let api = collection(&mut library, "API Paiements");
    let factures = folder(&mut library, &api, None, "Factures");
    let archives = folder(&mut library, &api, Some(&factures), "Archives");
    request(&mut library, &api, Some(&archives), "Ancienne facture");
    let broken = request(&mut library, &api, None, "Santé");
    let garbage = library.vault().seal("not json").unwrap();
    diesel::update(http_requests::table.find(&broken))
        .set(http_requests::document.eq(garbage))
        .execute(library.db())
        .unwrap();

    let candidates = store::search_candidates(&mut library).unwrap();
    let hits = search::rank(candidates.clone(), "exemple.fr/ancienne");

    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].url, "https://api.exemple.fr/Ancienne facture");
    assert_eq!(hits[0].place, ["API Paiements", "Factures", "Archives"]);
    let health = candidates
        .iter()
        .find(|candidate| candidate.hit.name == "Santé")
        .unwrap();
    assert_eq!(
        (health.hit.url.as_str(), health.hit.place.as_slice()),
        ("", ["API Paiements".to_string()].as_slice())
    );
}

/// Names and documents are sealed; a request's kind and method are columns, deliberately.
#[test]
fn names_and_documents_are_sealed_and_the_method_is_not() {
    let mut library = open_in_memory().unwrap();
    let api = collection(&mut library, "zq-collection");
    let folder_id = folder(&mut library, &api, None, "zq-folder");
    request(&mut library, &api, Some(&folder_id), "zq-request");

    let rows: Vec<(String, String, String, String)> = http_requests::table
        .select((
            http_requests::name,
            http_requests::document,
            http_requests::kind,
            http_requests::method,
        ))
        .load(library.db())
        .unwrap();

    let (name, document, kind, method) = &rows[0];
    assert!(!name.contains("zq-") && !document.contains("zq-") && !document.contains("exemple"));
    assert_eq!((kind.as_str(), method.as_str()), ("graphql", "PATCH"));
}

/// A row of a table, every string of it marked.
fn marked(key: &str, value: &str) -> engine::http::model::KeyValue {
    engine::http::model::KeyValue {
        key: key.to_string(),
        value: value.to_string(),
        description: "zq-row-description".to_string(),
        ..Default::default()
    }
}

/// A collection and a folder with settings of their own, then a request for each kind of
/// auth and both places a key goes. Answers the last request.
fn marked_tree(library: &mut Library) -> String {
    use engine::http::model::{
        ContainerSettings, Extraction, KeyPlace, RequestAuth, RequestBody, RequestScripts,
    };

    let api = collection(library, "zq-collection");
    let payments = folder(library, &api, None, "zq-folder");
    let settings = [
        (
            item(HttpItemKind::Collection, &api),
            RequestAuth::Bearer {
                token: "zq-collection-token".to_string(),
            },
        ),
        (
            item(HttpItemKind::Folder, &payments),
            RequestAuth::Basic {
                username: "zq-folder-user".to_string(),
                password: "zq-folder-password".to_string(),
            },
        ),
    ];
    for (container, auth) in settings {
        let own = ContainerSettings {
            auth,
            headers: vec![marked("X-Zq-Container", "zq-container-header")],
            scripts: RequestScripts {
                before: "zq-container-before()".to_string(),
                after: "zq-container-after()".to_string(),
                tests: "zq-container-tests()".to_string(),
            },
            ..ContainerSettings::default()
        };
        store::save_settings(library, &container, &own).unwrap();
    }

    let auths = [
        RequestAuth::Basic {
            username: "zq-basic-user".to_string(),
            password: "zq-basic-password".to_string(),
        },
        RequestAuth::Bearer {
            token: "zq-bearer-token".to_string(),
        },
        RequestAuth::ApiKey {
            name: "X-Zq-Key".to_string(),
            value: "zq-header-key".to_string(),
            place: KeyPlace::Header,
        },
        RequestAuth::ApiKey {
            name: "zq-key-name".to_string(),
            value: "zq-query-key".to_string(),
            place: KeyPlace::Query,
        },
    ];
    let mut last = String::new();
    for (index, auth) in auths.into_iter().enumerate() {
        let draft = HttpRequestDraft {
            collection_id: api.clone(),
            folder_id: Some(payments.clone()),
            name: format!("zq-request-{index}"),
            // The two columns left in the clear: nothing in them is what was typed.
            kind: RequestKind::Graphql,
            method: HttpMethod::Patch,
            document: RequestDocument {
                url: "https://zq-host.exemple.fr/v1?zq-param=zq-param-value".to_string(),
                params: vec![marked("zq-param", "zq-param-value")],
                headers: vec![marked("X-Zq-Header", "zq-header-value")],
                body: RequestBody::Json {
                    text: r#"{"password":"zq-body"}"#.to_string(),
                },
                auth,
                description: "zq-description".to_string(),
                scripts: RequestScripts {
                    before: "zq-request-before()".to_string(),
                    after: "zq-request-after()".to_string(),
                    tests: "zq-request-tests()".to_string(),
                },
                extractions: vec![Extraction {
                    path: "body.zq_rule_path".to_string(),
                    variable: "zqRuleVariable".to_string(),
                    secret: true,
                }],
                ..RequestDocument::default()
            },
        };
        last = store::create_request(library, &draft, "zq-request", t0())
            .unwrap()
            .id;
    }
    last
}

/// A send with its answer. What the mask replaces never reaches the vault: these are the
/// strings it lets through — a parameter typed by hand, a body, what was answered.
fn marked_send(library: &mut Library, request_id: &str) {
    use engine::http::history::{self, Sent};
    use engine::http::scripts::model::{Extracted, ScriptStop, ScriptsAnswer, TestResult};
    use engine::http::send::{Exchange, SentBody, SentResponse};
    use engine::notes::language::Language;

    let exchange = Exchange {
        method: HttpMethod::Options,
        url: "https://zq-sent-host.exemple.fr/login?zq-sent-param=zq-sent-value".to_string(),
        headers: vec![marked("X-Zq-Sent", "zq-sent-header")],
        body: SentBody::Text {
            text: "zq-sent-body".to_string(),
        },
    };
    let sent = Sent {
        kind: RequestKind::Http,
        name: "zq-sent-name".to_string(),
        request_id: Some(request_id.to_string()),
        exchange: exchange.clone(),
        secrets: Vec::new(),
        secret_values: vec![("token".to_string(), "zq-secret-value".to_string())],
        environment: Some(engine::http::history::SentEnvironment {
            name: "zq-sent-environment".to_string(),
            colour: engine::folders::model::FolderColour::Red,
        }),
        outcome: Ok(SentResponse {
            status: 418,
            reason: "zq-reason".to_string(),
            millis: 12,
            size: 2,
            url: "https://zq-answer-host.exemple.fr/home".to_string(),
            headers: vec![marked("X-Zq-Answer", "zq-answer-header")],
            body: "zq-answer-body".to_string(),
            binary: false,
            cut: false,
            incomplete: false,
            redirects: Vec::new(),
            language: Language::Json,
            pretty: Some("zq-pretty".to_string()),
            cookies: Vec::new(),
            exchange,
            graphql: None,
            // The failure, the tests and the extractions are sealed with the rest.
            scripts: ScriptsAnswer {
                failure: Some(ScriptStop {
                    name: Some("zq-script-holder".to_string()),
                    message: "zq-script-message".to_string(),
                    ..ScriptStop::default()
                }),
                tests: vec![TestResult {
                    name: "zq-test-name".to_string(),
                    actual: Some("zq-test-actual".to_string()),
                    ..TestResult::default()
                }],
                extracted: vec![Extracted {
                    path: "body.zq_extracted_path".to_string(),
                    variable: "zqExtractedVariable".to_string(),
                    found: true,
                }],
                wrote: true,
            },
        }),
    };
    let (summary, record) = history::record_of(&sent);
    history::store::record(library, Some(request_id), &summary, &record, t1()).unwrap();

    // Read back whole before the file is looked at: sealed, not lost.
    let entry = &history::store::list(library).unwrap()[0];
    assert_eq!(entry.method, HttpMethod::Options);
    assert_eq!(entry.status, Some(418));
}

fn marked_cookie(library: &mut Library) {
    use engine::http::cookies::{Change, JarCookie, store as jar};

    let cookie = JarCookie {
        name: "zq-cookie-name".to_string(),
        value: "zq-cookie-value".to_string(),
        domain: "zq-cookie-host.exemple.fr".to_string(),
        host_only: true,
        path: "/zq-cookie-path".to_string(),
        expires: None,
        secure: true,
        http_only: true,
        same_site: None,
        created: None,
    };
    jar::apply(library, &[Change::Set(cookie)], t1()).unwrap();
    assert_eq!(jar::count(library).unwrap(), 1);
}

fn marked_environments(library: &mut Library) {
    use engine::http::environments::{
        EnvironmentPatch, FilledBy, Variable, VariableKind, store as sets,
    };

    let variable = |kind: VariableKind| Variable {
        name: "zq-variable-name".to_string(),
        value: "zq-variable-value".to_string(),
        kind,
        filled_by: Some(FilledBy {
            request_id: None,
            name: "zq-filled-by".to_string(),
        }),
        ..Variable::default()
    };
    let staging = sets::create(library, "zq-environment", t0()).unwrap();
    sets::save(
        library,
        &staging.id,
        &EnvironmentPatch {
            protected: Some(true),
            variables: Some(vec![variable(VariableKind::Secret)]),
            ..EnvironmentPatch::default()
        },
        None,
    )
    .unwrap();
    sets::save_globals(library, &[variable(VariableKind::Text)], t0()).unwrap();
    assert_eq!(sets::list(library).unwrap().environments.len(), 1);
}

/// The notes' twin: what a reader of the file alone learns of the HTTP side. Every string typed
/// or answered carries `zq-`, so one that leaks is named by the assertion that finds it.
#[test]
fn nothing_typed_or_answered_is_readable_in_the_file_it_was_written_to() {
    use engine::db;

    let scratch = tempfile::tempdir().unwrap();
    let path = scratch.path().join("sealed.sqlite3");
    {
        let mut library = db::open(&path, db::test_vault().unwrap()).unwrap();
        let last = marked_tree(&mut library);
        marked_send(&mut library, &last);
        marked_cookie(&mut library);
        marked_environments(&mut library);
    }

    let raw = std::fs::read(&path).unwrap();
    let haystack = String::from_utf8_lossy(&raw);

    let leaked: Vec<String> = raw
        .windows(3)
        .enumerate()
        .filter(|(_, window)| *window == b"zq-")
        .map(|(at, _)| String::from_utf8_lossy(&raw[at..(at + 24).min(raw.len())]).into_owned())
        .collect();
    assert!(leaked.is_empty(), "in the clear: {leaked:?}");
    // The method of a send is in its sealed summary: no request here is an `OPTIONS`.
    assert!(
        !haystack.contains("OPTIONS"),
        "the method of a send is in the clear"
    );
    // A request's own kind and method are columns, deliberately: a reader learns that four
    // GraphQL `PATCH`es are filed in a folder of a collection, and when. This asserts the
    // decision rather than an accident.
    assert!(haystack.contains("PATCH"));
    assert!(haystack.contains("graphql"));
}
