# HTTP: requests and their answers

The HTTP area: the rail, a request in its tab, sending it and reading its answer, the history,
GraphQL, WebSocket, the cookie jar, and how collections are stored. [Home](../README.md)

**In short**

- Collections belong to the library; a request's document is sealed whole.
- Rust composes, sends, follows redirects, keeps the cookie jar and reads the answer; a send
  **never holds the lock**.
- A tab edits a draft; saving writes it whole.
- The history masks every secret it knows before sealing.
- A WebSocket lives in a task of its own; its traffic comes as events.

## The HTTP rail

The third area (`Ctrl+3`) opens on the library's collections: `http::rail`, in the library rail's
frame (its width, its hidden state), beside the open requests. The tree is Rust's (`http_tree`,
requests without their document); `state::http` holds it, and **every write is persisted, then the
tree read again**: a move or a copy renumbers what it touched, and the interface never guesses.

- **Only the rows in view are drawn**: a library holds thousands of requests. A request's row
  shows its method in its hue (`DEL`, `OPT` short), `GQL` for GraphQL and `WS` for a WebSocket; a
  line a level marks the depth.
- **A row's ⋯** creates (the three kinds behind « New request › », a sub-menu), renames in place,
  copies, deletes. Deleting first says what goes, counted by Rust (`count_http_contents`), and the
  open tabs with changes it would close, counted by the interface: only Rust knows what is
  deleted, only the interface what is typed.
- **A name field left keeps what was typed**, as a file explorer does; left empty or unchanged it
  writes nothing; Escape cancels. Enter, the button and the field left can each arrive for one
  name: one write.
- **Moving is a pointer drag or `Alt` with the arrows** (`state::http::moves`): `↑`/`↓` within the
  parent, `→` into the folder above, `←` out of the folder; a drop lands before, after or inside.
  Rust refuses a folder into itself. ⚠️ **A move made with the keys is shown and said**: the row
  and what now holds it are marked for `motion::MARK`, read from the tree **as Rust answered it**,
  and a sentence says where it went (« … is now in Auth »).
- **What is folded is the library's** (`notes.http.collapsed`), read as a file written by hand is
  read: anything but a list of ids folds nothing.
- The rail's head makes a collection; an empty rail offers « New collection » as a button; the tab
  bar ends with « New request ».

## A request in its tab

Opening a request gives it a tab (`http::tabs`, `state::http::tabs`): its method and name, a dot
while modified, a ×. Tabs are dragged along the strip, or moved by `Alt` and an arrow.

- **A tab edits a draft** beside what Rust holds; modified is the two differing, and saving
  (`Ctrl+S`) writes the draft whole. A request begun from « New request » is a draft alone, like a
  new note: the first save asks where it goes (`http::save_request`) and **creates what that place
  lacks** — a collection, a folder — in one write (`create_http_request_in`, every name checked
  before), so a refusal leaves no empty collection behind.
- **Closing a tab with changes asks first** (`http::close`). The tabs left open, and the one in
  front, are the library's (`notes.http.tabs`), reopened at the next launch.
- ⚠️ **A saved request's name and place are the tree's, and a tab follows it.** The rail renames,
  moves and deletes in the tree; a tab follows each tree read — a request gone closes its tab, one
  renamed takes the name in what is saved and in what is edited. A tab that kept the name it was
  opened with would write the old one back at its next save.
- **A request is created as what it is — HTTP, GraphQL, a WebSocket — and stays so**: `kind` is
  not in `HttpRequestPatch`. The method menu shows on an HTTP request alone.
- **The query and its table are kept in step by Rust** (`http::query::sync`): the side edited
  wins, nothing is decoded (`{{page}}` and `%20` read back as typed), a disabled row stays in the
  table and out of the URL. An answer is applied only if nothing was typed meanwhile.
- **The URL lights its `{{variables}}`** (`http::request::url`), and the variables a request uses
  are listed beside it.
- ⚠️ **A header that cannot be sent is refused where it is typed.** The rule is the model's
  (`http::model::header_fault`): a name is an HTTP token, a value holds no line break nor control
  character, a `{{variable}}` stands for a letter until filled, a row switched off is not judged.
  Three places apply it: the headers' table marks the row (`header_faults`; `Name: value` typed
  in a name is split by `headers_from_text`, several lines pasted fill a row each);
  `save_http_settings` refuses it; `compose` checks every header before sending and answers
  `SendError::Header` with who wrote it (« the header X-Recette: 1, inherited from the folder
  Recette »).
- **A body is a kind and its content** — none, JSON, text, a form, multipart, a file. A file is a
  **path**, read by Rust at send (`SENT_FILE_MEGABYTES`, 64): its bytes never enter the library.
  `describe_http_body` answers the `Content-Type` it implies and, for JSON, why it does not read;
  Prettier formats it. Choosing another kind empties none: the one left comes back as it was,
  for as long as the tab is open.
- **A `GET` that carries a body says so**: `describe_http_body` is asked with the method and
  answers `unusual` (`RequestBody::is_unusual_on`), shown above the body with « Switch to None »
  and as a mark on the Body tab.
- **What leaves without a row of its own is listed above the headers, and the list is Rust's**
  (`implied_http_headers` → `send::implied`): the body's `Content-Type`, the headers handed down
  and from where, the application's `User-Agent` and `Accept`, the `Host`. It is read from the
  function that writes the headers (`written`), so it cannot say something a send does not do. The
  auth's header is not in it: it is a secret.
- **An auth is inherited by default.** A collection and a folder carry settings of their own (an
  auth, headers, transport, scripts), sealed; `inherited_http_settings` resolves what a request
  gets — the nearest auth set, every header above (a folder's overriding its collection's by name),
  each with **where it comes from**. The secret half of an auth is masked until asked for.

## Sending a request, and its answer

`send_http_request` (`http/send.rs`) reads what the request inherits in a db job, reads its files
outside it, and sends with `reqwest` on rustls (the platform's verifier, the system's roots).
⚠️ **A send never holds the lock**, or a 30-second request would stall every other call
(→ "The concurrency rules").

- **What leaves is composed first** (`compose`, tested without a network): the inherited headers,
  its own over them by name, the auth — Basic, Bearer, a key in a header or the query — unless an
  `Authorization` is typed, the body and its `Content-Type`. A URL without a scheme goes over
  `http://`. A `{{variable}}` no level sets stops it, by name (→ "Variables, and where each
  resolves from").
- **A request names the application**: `User-Agent: <name>/<version>` (`send::USER_AGENT`) unless
  a row writes one; many APIs answer 403 without. A row **switched off**, in the request or above
  (`Inherited::user_agent_off`), sends none. `Accept: */*` is written the same way, so the history
  shows it as sent.
- ⚠️ **Redirects are followed by `send`, one request a hop**, not by the client (`Policy::none()`):
  `reqwest` has no jar, so a cookie set on a 302 — nearly every login — would be lost. Each hop's
  `Set-Cookie` goes through the jar's rules as it arrives (`cookies::received`, `cookies::apply`
  on the copy read in the job), and each hop is sent the line the jar gives **for its own URL**.
  `Hop::after` holds what a browser does, one rule a test: 301/302/303 become a `GET` without a
  body, 307/308 send both again; another host or port gets no `Authorization`, no typed `Cookie` and
  no header that carries a secret (`secret_headers`: the API key's, and any a secret variable is
  written in); a `Referer` never goes from `https` to `http`. The delay is the whole chain's.
- **A failure is a code** — the variable, the URL, the name not resolving, refused, TLS, timeout,
  too many redirects, an unreadable file, cancelled — read off reqwest's error and its chain of
  causes (`send::cause_of`). ⚠️ `io::Error::source` skips the error it wraps, where rustls puts its
  own: the walk follows `get_ref`. A timeout and a redirect too many carry the value in force and
  who set it (`transport::Limit`: request, folder, collection or default), so the sentence names
  the level to change.
- **A send runs as a task, under an id the interface chose** (`state::http::send`), which
  `cancel_http_send` aborts. The answer's text crosses up to 1 MB (`SHOWN_LIMIT`); the bytes, up to
  64 MB (`KEPT_LIMIT`), stay in Rust under that id for « Save to a file » (`save_http_response`,
  staged then renamed), until the tab closes or sends again.
- **`Ctrl+Enter` sends the tab in front**, and Send becomes Cancel. A send on its way shows a
  spinner and the time elapsed, counted from the send's start, not from when the tab was shown.
- **The height is shared between the request and its answer** from the line between them
  (`widgets::split_handle`: a drag, the arrows, Home/End; `httpRequestShare`, the area's, 0 for
  automatic).

**Reading the answer is Rust's too** (`http/response.rs`, drawn by `http::response`): its bytes are
undone of the compressions `Content-Encoding` lists (gzip, deflate, br, zstd), to `KEPT_LIMIT` at
most, then read in the charset the type names (`http/body.rs`). The client asks for none and undoes
none: it would take the header away, and the headers are shown as received. The body's
language comes from its `Content-Type`; the cookies are the `Set-Cookie` headers parsed; the
exchange is the request as composed. JSON is laid out by **re-indenting its tokens**, never by
re-serialising: `serde_json` would round `12345678901234567890` and write `1.10` as `1.1`. ⚠️ To
16 MB at most (`LAID_OUT_AT_MOST`), or it is shown as it came: two spaces a level, thousands of
levels deep, write gigabytes out of a few kilobytes.

| Tab           | Shows                                                                                       |
| ------------- | ------------------------------------------------------------------------------------------- |
| Body          | formatted (coloured, plain past 256 KB), raw, and for JSON the visualiser's graph and tree; an image from Rust (`http_response_image`, 10 MB at most) |
| Headers       | as received, with their count                                                               |
| Cookies       | what the answer set, and by which hop                                                       |
| Timeline      | the redirects, then the request as it left and the response as it came; no DNS or TLS timings (reqwest measures none) |
| Errors        | a GraphQL answer's errors, with their path and location                                     |

The status is drawn by family (`2xx`…`5xx`), at a contrast held by the theme's test. « Copy »
copies the body as it came; « Save as a note » makes a snippet in the body's language. « Clear »
clears the pane, not the history.

## The history of what was sent

**Every send that left is written** (`http_history`), after the answer, in a job; a request refused
before leaving, or cancelled, is not. The write never costs the answer: a failure is logged, and
the interface is told (`SendNotKept`).

- **Sealed, in two parts**: the summary a list shows (name, URL, method, status, time, size,
  failure, environment) and the record an entry opens (the exchange, the answer cut to 256 KB).
  Only the instant and the request id stay plain (`ON DELETE SET NULL`).
- ⚠️ **Secrets are masked before they are sealed**, both ways. Sent (`history::mask`):
  `Authorization` keeps its scheme (`Bearer ••••••••`), `Proxy-Authorization` and `Cookie` lose
  their value, an API key by the name `compose` hands on, a URL's password. Answered
  (`masked_answer`): a `Set-Cookie` keeps its name and attributes, every URL the answer names is
  masked like the one sent.
- **A secret variable shows by its name** (`Outgoing.secret_values`, `variables::hide`): the live
  timeline and the history write each secret's value as its `{{name}}`, over the request and the
  whole answer, so a server echoing a token keeps none. A value under three characters is not
  looked for. « Reopen » puts the `{{name}}` back, which resolves again.
- **What the request sent as a secret is masked where the answer says it back**
  (`history::sent_secrets`); a note made of an answer goes through the same
  (`http_response_note`).
- ⚠️ **The limit of the mask**: it knows the secrets a request **declares**. A token typed by hand
  in a body, or answered in a body, is kept as it is — sealed, and shown to whoever opens the entry.
  A test asserts that limit.
- **Kept 30 days and 500 entries** (`RETENTION_DAYS`, `KEPT_AT_MOST`), purged at each write and at
  unlock (`history::sweep_at_startup`). « Clear the history » asks Rust how many it removes first.
- **One send is deleted without being asked** and put back from the undo bar
  (`delete_http_history_entry` answers it whole, `restore_http_history_entry` writes it back under
  its id and instant).
- ⚠️ **« Reopen » puts a send back onto the request it came from** (`http_history_onto_request` →
  `history::onto`), in its own tab, as changes not saved: method, URL, parameters, headers, body,
  over what the request holds, which keeps its auth, its settings and **every secret** (a header
  held masked takes the request's own row back, never the dots). The request gone, it is a draft
  named after the send (`http_history_draft`, without what is written again by itself:
  `send::is_default`).
- **Listed by local day** (`by_day`), newest first; a row shows the host, then the path that tells
  it from the next (`history::url_parts`). The list's width is a setting (`httpHistoryListWidth`). The
  history replaces the workspace while open (`http::history`, `state::http::history`), and reads
  again whenever a send ends.

## A GraphQL request

**A GraphQL request is an HTTP one whose body Rust writes** (`http/graphql.rs`). Its document
carries the query, the variables as typed, the operation chosen, and whether it goes as a GET.

- **Sent as a POST with a JSON body**, or as a GET with `query`, `variables` and `operationName` in
  the query string. ⚠️ The variables are copied as typed (`RawValue`), never re-serialised: a number
  past `f64` would be rounded. Not a JSON object, the send fails (`HttpGraphqlVariables`).
- **It says what it can before it is sent** (`describe_graphql`, at each keystroke, one pass of
  `graphql::scan` past strings, block strings and comments): its operations and the variables each
  declares, the first sign that does not pair, by line and column — **above** each box, on a line
  kept whether or not something is said, so the text typed never jumps. It warns and stops nothing.
  For the variables: what they are, why they do not read, those declared without a value
  (« Add » writes a `null` for each, `add_graphql_variables`, the object kept as typed), and the
  keys no operation declares.
- **An answer of errors and no data opens on « Errors »**; with data, on the body, the tab's count
  in red. A badge counts the errors whatever the status: a 200 that carries some is no success.
- Introspection and completion from a schema are out of scope.

## A WebSocket

**The socket lives in Rust** (`http/websocket.rs`, `tokio-tungstenite` on rustls), a task a socket,
under an id the interface chose (`state::http::sockets`). The document carries the subprotocols
asked for and the messages kept to send again.

- **Connecting reuses `compose`**: the inherited headers, the auth and the `{{variable}}` check are
  a request's. A refusal is `HttpWebsocketRefused` with its status.
- **It opens on `ws://`, `wss://` or a bare host** (`websocket::socket_url`); any other scheme is
  refused before anything is tried (`HttpWebsocketScheme`), with its `twin` on a socket's scheme a
  click away in the log.
- ⚠️ **A failure is read by one function for a request and a socket** (`send::cause_of`), by its
  code before its words: Windows words its errors in the system's language.
- **`Ctrl+Enter` in the message sends it**; on a socket that is not open it says so and connects
  nothing. Enter alone is a new line.
- **What follows comes as events** (`EngineEvent::Socket`): opened (with the subprotocol taken),
  sent (once the frame left), received (cut at 64 KB; a binary message only sized), closed, failed.
  A close asked for ends the task after 3 s whatever the server answers.
- ⚠️ **Closing the tab closes the socket; opening another library closes them all**
  (`Sockets::close_all`). Closing a live socket's tab asks first, in the same question as unsaved
  changes.
- The lower half is the **log** (`http::socket_log`): each event's time, direction and size,
  filterable, only the rows in view drawn, the newest 500 kept.

## How a request travels, and the cookie jar

**Transport settings inherit field by field** (`http/transport.rs`): a collection, its folders and
the request each hold a `TransportSettings` of optional fields, which `transport::resolve` lays
over `Transport::default()` from the collection down — the timeout (never under 100 ms, the whole
chain's), redirects followed or not and how many, TLS verified or not, the jar used or not. The
Settings tab shows beside each unset field what it takes from above. `Inherited::limits` says
which level set the timeout and the redirects, for the failure that names it.

**The jar is the library's, sealed whole** (`http_cookies`, `http/cookies.rs`): the domain is
sealed too — which sites one talks to is not for the file to say — so matching (domain, path,
`Secure`, expiry) runs in Rust over the jar read whole, and only `expires_at` stays plain for the
purge. A `Cookie` header typed by hand wins over the jar for its host.

- **A `Domain` is refused where a browser refuses it**: another site's, a public suffix (the `psl`
  crate, its list compiled in), any domain above an IP address.
- **Of two paths of one length, the older cookie is sent first** (RFC 6265 § 5.4,
  `JarCookie::created`, sealed with the rest).
- **`Expires` is read as RFC 6265 § 5.1.1 reads it** (`cookie_date`); one that does not read lasts
  the session.
- **A `Max-Age` is cut to 400 days** (`LONGEST_AGE`), as browsers do: a server's number can be past
  any date, and adding it to now would end the application.
- **Reading the whole jar was measured**: 0.48 ms at 500 cookies (`benches/commands.rs`), a third of
  an `update_note`.
- **The manager** (`http::cookie_jar`, from the rail's foot) lists by domain and deletes one, a
  domain's or all, the count asked of Rust first.

## HTTP collections in the library

The requests live in collections that belong to the **library**, not to a space:
`http_collections`, `http_folders` nested by `parent_id`, `http_requests` in a collection and
possibly a folder (→ "What is sealed, and what is not"). A request's **document** and a container's
**settings** are each one JSON document whose every field is `#[serde(default)]`, so a part added
later needs no migration.

- **One order under a parent**: folders and requests under the same parent share `position`, so a
  folder can sit between two requests; a move or a copy renumbers the parent it touches.
- **A deletion cascades** — a collection's folders and requests, a folder's sub-folders — and
  `count_http_contents` says it first. A folder never moves into itself, nor a request into another
  collection's folder (`InvalidInput`).
- **A copy is named by the interface** (« (copy) » is a word) and lands right after its original.
- The launch copy and a restore carry them; a notes export does not.
