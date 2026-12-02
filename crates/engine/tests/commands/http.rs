use engine::error::ErrorCode;
use engine::http::environments::Variable;
use engine::http::model::{
    ContainerSettings, HttpItem, HttpItemKind, HttpMethod, HttpNode, HttpRequestDraft,
    HttpRequestPatch, KeyValue, NewPlace, RequestBody, RequestDocument, RequestKind, RunEntry,
};
use engine::http::query::QuerySide;
use engine::http::{
    check_http_headers, create_http_collection, create_http_folder, create_http_request,
    create_http_request_in, describe_http_body, duplicate_http_item, http_settings, http_tree,
    implied_http_headers, inherited_http_settings, read_http_headers, rename_http_item,
    save_http_request, save_http_run_order, save_http_settings, search_http_requests,
    sync_http_query,
};

use super::{Session, code};

fn draft(collection_id: &str, name: &str) -> HttpRequestDraft {
    HttpRequestDraft {
        collection_id: collection_id.to_string(),
        folder_id: None,
        name: name.to_string(),
        kind: RequestKind::Http,
        method: HttpMethod::Get,
        document: RequestDocument {
            url: format!("https://api.exemple.fr/{name}"),
            ..RequestDocument::default()
        },
    }
}

fn row(key: &str, value: &str) -> KeyValue {
    KeyValue {
        key: key.to_string(),
        value: value.to_string(),
        ..KeyValue::default()
    }
}

fn collection(session: &Session, name: &str) -> String {
    session
        .call(|e| create_http_collection(e, name))
        .unwrap()
        .id
}

fn collection_item(id: &str) -> HttpItem {
    HttpItem {
        kind: HttpItemKind::Collection,
        id: id.to_string(),
    }
}

#[test]
fn collections_answer_locked_before_a_library_is_open() {
    let session = Session::locked();

    assert_eq!(code(session.call(http_tree)), ErrorCode::Locked);
    assert_eq!(
        code(session.call(|e| create_http_collection(e, "API"))),
        ErrorCode::Locked
    );
}

/// Every name is checked before anything is read: a blank one is refused even on a library
/// that is not open, and nothing is written.
#[test]
fn a_blank_name_is_refused_before_anything_is_read() {
    let locked = Session::locked();
    let open = Session::open();
    let api = collection(&open, "API");
    let request = open
        .call(|e| create_http_request(e, &draft(&api, "Login")))
        .unwrap();
    let item = HttpItem {
        kind: HttpItemKind::Request,
        id: request.id.clone(),
    };
    let place = |collection: Option<&str>, folder: Option<&str>| NewPlace {
        collection: collection.map(str::to_string),
        folder: folder.map(str::to_string),
    };
    let blank_name = HttpRequestPatch {
        name: Some(" ".to_string()),
        ..HttpRequestPatch::default()
    };

    for session in [&locked, &open] {
        let answers = [
            session.call(|e| create_http_collection(e, " ")).map(|_| ()),
            session
                .call(|e| create_http_folder(e, &api, None, ""))
                .map(|_| ()),
            session
                .call(|e| create_http_request(e, &draft(&api, "  ")))
                .map(|_| ()),
            session
                .call(|e| create_http_request_in(e, &draft(&api, "Ok"), &place(Some(" "), None)))
                .map(|_| ()),
            session
                .call(|e| create_http_request_in(e, &draft(&api, "Ok"), &place(None, Some(""))))
                .map(|_| ()),
            session
                .call(|e| save_http_request(e, &request.id, &blank_name))
                .map(|_| ()),
            session.call(|e| rename_http_item(e, &item, "")),
            session
                .call(|e| duplicate_http_item(e, &item, " "))
                .map(|_| ()),
        ];
        for answer in answers {
            assert_eq!(code(answer), ErrorCode::InvalidInput);
        }
    }
    assert_eq!(open.call(http_tree).unwrap().collections.len(), 1);
}

/// What is created, renamed and copied through the services is trimmed.
#[test]
fn names_typed_through_the_services_are_trimmed() {
    let session = Session::open();
    let api = collection(&session, "  API ");
    let request = session
        .call(|e| create_http_request(e, &draft(&api, " Login ")))
        .unwrap();
    let item = HttpItem {
        kind: HttpItemKind::Request,
        id: request.id.clone(),
    };

    session
        .call(|e| rename_http_item(e, &item, " Sign in "))
        .unwrap();
    session
        .call(|e| duplicate_http_item(e, &item, " Sign in 2 "))
        .unwrap();

    let tree = session.call(http_tree).unwrap();
    assert_eq!(
        (
            request.name.as_str(),
            tree.collections[0].collection.name.as_str()
        ),
        ("Login", "API")
    );
    let names: Vec<&str> = tree.collections[0]
        .children
        .iter()
        .map(|node| match node {
            HttpNode::Request { request } => request.name.as_str(),
            HttpNode::Folder { folder, .. } => folder.name.as_str(),
        })
        .collect();
    assert_eq!(names, ["Sign in", "Sign in 2"]);
}

/// Key `X-Recette: 1` in a folder's settings was stored as typed, and every request under it
/// then failed: refused where it is typed, named by its row, and nothing saved.
#[test]
fn a_header_that_cannot_be_sent_is_refused_in_the_settings() {
    let session = Session::open();
    let api = collection(&session, "API");
    let item = collection_item(&api);
    let with = |key: &str, value: &str| ContainerSettings {
        headers: vec![row("Accept", "*/*"), row(key, value)],
        ..ContainerSettings::default()
    };

    let name = session
        .call(|e| save_http_settings(e, &item, with(" X-Recette: 1 ", "x")))
        .unwrap_err();
    let value = session
        .call(|e| save_http_settings(e, &item, with("X-Id", "a\nb")))
        .unwrap_err();

    assert_eq!(name.code, ErrorCode::HttpHeaderName);
    assert_eq!(
        name.params.get("header").map(String::as_str),
        Some("X-Recette: 1")
    );
    assert_eq!(value.code, ErrorCode::HttpHeaderValue);
    assert_eq!(
        session.call(|e| http_settings(e, &item)).unwrap(),
        ContainerSettings::default()
    );
}

/// The dialog does not hold the run order: the one the runner left is kept through a save.
#[test]
fn saving_settings_keeps_the_run_order_the_runner_left() {
    let session = Session::open();
    let api = collection(&session, "API");
    let item = collection_item(&api);
    let order = vec![RunEntry {
        id: "r-1".to_string(),
        enabled: false,
    }];
    let variables = vec![Variable {
        name: "host".to_string(),
        ..Variable::default()
    }];
    let with_variables = ContainerSettings {
        variables: variables.clone(),
        ..ContainerSettings::default()
    };

    session
        .call(|e| save_http_run_order(e, &item, order.clone()))
        .unwrap();
    session
        .call(|e| save_http_settings(e, &item, with_variables))
        .unwrap();

    let saved = session.call(|e| http_settings(e, &item)).unwrap();
    assert_eq!((saved.run_order, saved.variables), (order, variables));
}

/// What a body implies, whether a JSON one reads, whether its method seldom carries one: said,
/// none decided.
#[test]
fn a_body_says_its_type_whether_it_reads_and_whether_it_is_unusual() {
    let json = |text: &str| RequestBody::Json {
        text: text.to_string(),
    };

    let broken = describe_http_body(&json("{\"a\":"), HttpMethod::Get).unwrap();
    let blank = describe_http_body(&json("  "), HttpMethod::Post).unwrap();
    let none = describe_http_body(&RequestBody::None, HttpMethod::Get).unwrap();

    assert_eq!(broken.content_type.as_deref(), Some("application/json"));
    assert!(broken.problem.is_some() && broken.unusual);
    assert!(blank.problem.is_none() && !blank.unusual);
    assert_eq!((none.content_type, none.unusual), (None, false));
}

/// What a request sends without a row of its own, read as a send reads it: what its collection
/// hands down, or nothing above it when it is filed nowhere yet.
#[test]
fn the_headers_a_request_sends_unasked_include_what_its_collection_hands_down() {
    let session = Session::open();
    let api = collection(&session, "API");
    let item = collection_item(&api);
    let settings = ContainerSettings {
        headers: vec![row("X-Tenant", "acme")],
        ..ContainerSettings::default()
    };
    session
        .call(|e| save_http_settings(e, &item, settings))
        .unwrap();
    let document = RequestDocument::default();

    let filed = session
        .call(|e| implied_http_headers(e, RequestKind::Http, &document, Some(api.clone()), None))
        .unwrap();
    let loose = session
        .call(|e| implied_http_headers(e, RequestKind::Http, &document, None, None))
        .unwrap();
    let inherited = session
        .call(|e| inherited_http_settings(e, &api, None))
        .unwrap();

    assert!(
        filed
            .iter()
            .any(|header| header.name == "X-Tenant" && header.value == "acme")
    );
    assert!(!loose.iter().any(|header| header.name == "X-Tenant"));
    assert!(loose.iter().any(|header| header.name == "User-Agent"));
    assert_eq!(inherited.headers[0].header.key, "X-Tenant");
}

/// The rules are the model's: the table marks each row, a pasted line becomes rows, the edited
/// side of a query wins.
#[test]
fn the_editor_s_helpers_answer_by_the_model_s_rules() {
    let faults = check_http_headers(&[row("Ok", "1"), row("Bad name", "1")]).unwrap();
    let rows = read_http_headers("Accept: application/json\nnot a header").unwrap();
    let synced = sync_http_query("https://shop.test/?a=1", &[], QuerySide::Url).unwrap();

    assert_eq!((faults[0], faults[1].is_some()), (None, true));
    assert_eq!(rows, [row("Accept", "application/json")]);
    assert_eq!(synced.params, [row("a", "1")]);
}

/// The palette finds a request by what was typed, ranked by the core.
#[test]
fn the_palette_finds_requests_through_the_service() {
    let session = Session::open();
    let api = collection(&session, "API");
    for name in ["Login", "Health"] {
        session
            .call(|e| create_http_request(e, &draft(&api, name)))
            .unwrap();
    }

    let hits = session.call(|e| search_http_requests(e, "log")).unwrap();

    let names: Vec<&str> = hits.iter().map(|hit| hit.name.as_str()).collect();
    assert_eq!(names, ["Login"]);
}
