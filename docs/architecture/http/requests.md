# HTTP: requests and their answers

The HTTP rail, a request in its tab, sending it and reading its answer, the history, GraphQL, WebSocket, the cookie jar, and how collections are stored. [Home](../README.md)

## The HTTP rail

The third area (`Ctrl+3`, `http/`) opens on the collections of the library: `HttpRailComponent`
in the library rail's frame — its width, its hidden state, the titlebar carrying the switch
while it is hidden — and the open request beside it. ⚠️ Its rows are compact so that the rail's
floor of 160px is enough, not merely allowed: 8px a level (`--indent`), nothing held on a
request's row for a caret it does not have, the long methods in three letters (`shortBadge`:
`DEL`, `OPT`, in the tabs too), and `⋯` drawn over the end of the row on hover or focus
instead of holding its width at rest — the row says when through `--node-menu-opacity`, since
its stylesheet cannot reach into the menu's. The tree is Rust's (`http_tree`); the rail lays it
flat (`railRows`, `core/services/http/http-tree.ts`), each row at its depth, a request after its
method in its colour (`http-method-hues`), `GQL` for GraphQL and `WS` for a WebSocket.

- **A row's `⋯` is a component of its own** (`HttpNodeMenuComponent`, `MenuTriggerDirective` as a
  host directive), so a row listens to the document only while its menu is open. Creating and
  renaming are a field in place; deleting first shows what goes with it, counted by Rust —
  and, **counted by the front**, the open tabs it would close with changes not saved
  (`requestsUnder` in the tree, `HttpTabsStore.unsavedAmong`): Rust knows what is deleted,
  only the front what is typed. One question, one more sentence, read as the question stands.
  ⚠️ Its panel is `position: fixed`, measured from the viewport: nothing between it and the
  page may carry a `transform`, which would become the box it is measured from — the host is
  centred on its row with a flex box for that reason.
- **A name field left keeps what was typed**, as a file explorer does: `focusout` on the form,
  for anything outside it, creates or renames; left empty or with the same name, it closes and
  writes nothing; Escape cancels. ⚠️ Enter, the form's button and the field left can each arrive
  for one name — a field removed while focused loses its focus too — so `settleCreate` and
  `settleRename` take the form before they await anything, and act only for the form that is
  still the open one. From the field to its own button is not leaving.
- **Two things are begun here, and neither behind a bare « + »**: they were a few pixels
  apart, the same glyph at the same size. The rail's head draws what it makes (`folder-plus`)
  and names it, « ＋ Collection », once the rail is wide enough to hold it beside the title
  (`WORDED_FROM_PX`); an empty rail offers « Nouvelle collection » as a button rather than
  pointing at a glyph; and the tab bar ends with « + Nouvelle requête ».
- **A row's menu keeps the three kinds of request behind one entry**, « Nouvelle requête › »,
  and a submenu beside the panel — the idiom of a card's « Priorité › »: a sibling panel, so
  the first one's arrows do not walk into it, opened by the pointer resting on its entry, a
  click or `→`, folded by `←` and first on Escape (`MenuTriggerDirective.handleEscape`).
  Listed flat they made eight entries of a menu opened to rename something.
- **Moving is pointer events and `Alt` with the arrows**, never HTML5 drag and drop. `↑`/`↓`
  within the parent, `→` into the folder above, `←` out of the folder; a drag lands before or
  after a row, or inside a folder or a collection when it is let go mid-row. Both turn into one
  `RailMove` (`keyMove`, `dropMove`), refused when it would change nothing or put a folder into
  itself — Rust refuses that too. The click that ends a drag opens nothing.
- **A move made with the keys is shown and said.** The pointer shows where a drop would land;
  the keys showed nothing, and at 8px a level a row above a folder looks like a row inside it.
  After each one, `landing` (`http-tree.ts`) reads the tree **as Rust answered it** — never the
  move that was asked — and the rail marks the row and what now holds it (`data-moved="row"`,
  `"parent"`) for `MARK_MS`, scrolls the row into view, and says where it went in a live
  region (`role="status"`, kept in the page so that its change is announced): « … est
  maintenant dans Auth », « … à la racine de API », « … avant Login ». A move that cannot be
  made is said the same way (`refusal`). ⚠️ The mark is a style the fade comes down to, so it
  shows where animations are cut short; and a row moved twice keeps its attribute, so the
  tree's `data-beat` swaps the animation's name — the only thing that starts one again.
- **A line a level** is drawn in each row's indent (`.node-row::before`), so depth is read at
  rest and not only during a move.
- **What is folded is the library's**, in its preferences (`devnotes.notes.http.collapsed`), and
  read the way a file written by hand is read: anything but a list of ids folds nothing.
- Every write is persisted, then the tree read again: a move or a copy renumbers what it touched,
  and the front never guesses the order.

## A request in its tab

Opening a request gives it a tab (`HttpTabsStore`, `http/request/`): its method and name, a dot
while modified, a `×`. A tab edits a **draft** — name, method and the request's parts — beside
what Rust holds; modified is the two differing, and saving (`Ctrl+S`) writes the draft whole. A
request made from « Nouvelle requête » is a draft alone, like a new note: it writes nothing until
it is saved, and the first save asks where it goes — and **creates what that place lacks**
(`SaveRequestDialogComponent`): with no collection the place is a name to type, the menu of
places ends with « Nouvelle collection… », and a folder can be named under the place chosen.
⚠️ One write, `create_http_request_in` (`store::create_request_in`, one transaction, every
name checked before it): a request that is refused leaves no empty collection behind it. The
tab takes the place Rust answers, and `HttpCollectionsStore.reveal` unfolds what would hide it. Closing a modified tab asks first. Which requests
were open, and which was in front, is the library's (`devnotes.notes.http.tabs`), reopened at
the next launch without those deleted since.

⚠️ **A saved request's name and place are the tree's, and a tab follows it.** The rail renames,
moves and deletes in the tree; a tab that kept the name it was opened with showed the old one
after a rename from the rail, and its next save — which writes the draft whole — put it back
over the new one. `HttpTabsStore` follows every tree that is read (an effect on
`HttpCollectionsStore.tree`, once `loaded`, the tabs read untracked): a request gone closes its
tab, one moved inherits from where it now sits, one renamed takes the name in what is saved
_and_ in what is being edited, the rest of the draft untouched. The other way, a save reads the
tree again, since the rail shows the name and the method. Renaming a folder or a collection
bumps `settingsRevision`: its name is in what its requests inherit « from ».

- **The query and its table are kept in step by Rust** (`query::sync`, `http/query.rs`):
  the side that was edited wins, nothing is decoded — `{{page}}` and `%20` read back as typed —
  a disabled row stays in the table and out of the URL, and a description follows its key. The
  answer is applied only if nothing was typed meanwhile.
- **The URL is a real input drawn transparent over a copy that lights its `{{variables}}`**
  (`UrlFieldComponent`): caret, selection and undo stay the browser's. ⚠️ Both layers carry the
  same metrics, declared after `text-field`, whose `all: unset` would otherwise zero the field's
  padding and put every glyph a padding off the copy.
- ⚠️ **A request is created as what it is — HTTP, GraphQL, a WebSocket — and stays so.** The two
  others were the last entries of the method menu, a kind filed among verbs, and were not
  found. The kind is chosen where a request begins: « + Nouvelle requête » at the end of the
  tab bar (`NewRequestMenuComponent`, a split button as the notes' « Nouvelle note » is —
  HTTP in one click, the three kinds behind its chevron, each with its badge and a line that
  says what it is for; ⚠️ in the surface colour, not the amber fill: here that one is
  « Envoyer »), a collection's or a folder's menu, the buttons of the empty workspace. `kind` is not in
  `HttpRequestPatch`: an update has nothing to change it by, so there is nothing to refuse. The
  method menu holds methods and shows on an HTTP request alone; the two others say their kind
  in its place, a label. A copy keeps it, and so does a send reopened as a draft
  (`HistorySummary::kind`).
- The headers' names are proposed from the HTTP headers reference, those a server alone writes
  left out. Settings, scripts and tests join the tabs with their tickets.
- ⚠️ **A header that cannot be sent is refused where it is typed.** Nothing checked a name: key
  `X-Recette: 1` in a folder's settings was stored as typed, and every request under the folder
  failed « this URL cannot be sent » — the client's builder says so for a header it refuses.
  The rule is the model's (`http::model::header_fault`): a name is an HTTP token, a value holds
  no line break nor control character, a `{{variable}}` stands for a letter until it is filled,
  and a row switched off is not judged. Three places apply it:
  - `KeyValueTableComponent` as `headers` asks `model::header_faults` and marks the row, with the
    reason under the table; a parameter or a form field takes any character and is asked
    nothing. `Nom: valeur` typed in a name is split by `model::headers_from_text` — what follows the
    first colon goes to the value when there is none, and the caret with it — and several lines
    pasted there fill a row each (the field alone would take them on one line). ⚠️ Every change
    starts from `latest`, what the table last emitted, not from its `rows` input: the input
    only follows at the next change detection, and a value typed right after the split — or an
    answer from Rust arriving before the screen — started from a row already replaced and put
    the colon back in the name;
  - `save_http_settings` refuses it: stored, it failed requests one by one. A request's own
    rows are saved as typed — a tab is a draft, and it shows the mark;
  - `compose` checks every header before the client builds it and answers `SendError::Header`,
    with who wrote it: its own code (`httpHeaderName`, `httpHeaderValue`), the sentence picked
    by `source` as for a timeout — « L'en-tête « X-Recette: 1 », hérité du dossier « Recette » ».
- **A body is a kind and its content** — none, JSON, text, a form, multipart, a file. A file is a
  **path**, read by Rust when the request is sent: its bytes never enter the library.
  `describe_http_body` answers the `Content-Type` the body implies and, for JSON, why it does
  not read (the JSON explorer's own parser and words). Prettier formats it, as it does a snippet.
- **A body is sent whatever the method, and a `GET` that carries one says so.** A `POST` switched
  to `GET` keeps its body and sends it — some APIs do read one — and nothing said it.
  `describe_http_body` is asked with the method and answers `unusual`
  (`RequestBody::is_unusual_on`: a `GET` or a `HEAD`, and something that leaves — a kind chosen
  and left empty is no body; `DELETE` and `OPTIONS` do not warn): the rule is Rust's, the editor
  keeps no list of methods. It shows as a line above the body, with « Passer à Aucun », and as a
  mark on the « Corps » tab — the method changes while another tab is in front.
- **Choosing another kind of body empties none** (`HttpTabsStore.chooseBodyKind`): the one left
  is set aside by tab and comes back as it was — « Passer à Aucun » would otherwise cost the
  text it warns about. A text is kept under JSON and plain alike, so it still travels between
  the two. For as long as the tab is open, never written: a request saves the body it shows.
- **What leaves without a row of its own is listed above the headers' table, and the list is
  Rust's** (`implied_http_headers` → `send::implied`): the body's `Content-Type`, the headers
  handed down with where from, the application's `User-Agent` and `Accept` « par défaut », the
  `Host` « d'après l'URL ». It is read from the very function `compose` writes the headers with
  (`written`, each header with who wrote it), so the list cannot say something a send does not
  do — it once was decided in the editor, from the body alone. Asked again when the kind, the
  URL, a header, the auth, the body's kind or the place changes, not at each key of the body;
  the last answer stays on screen while the next is read (`RequestEditorComponent.lastOf`, a
  `linkedSignal` by tab, which the body's answer goes through too), or the table under it would
  jump. The auth's own header is not in it: its tab says it, and it is a secret.
- **An auth is inherited by default.** A collection and a folder carry settings of their own —
  an auth and headers, sealed like a request's document — and `inherited_http_settings` resolves
  what a request at a place gets: the nearest auth set, every header above, a folder's overriding
  its collection's by name, each with **where it comes from**. Saving settings moves
  `HttpCollectionsStore.settingsRevision`, so an open tab reads it again. The secret half of an
  auth is masked until asked for, and in a summary unless it is a `{{variable}}`.

## Sending a request, and its answer

**Rust sends; the WebView never will** — `connect-src` allows the IPC and nothing else.
`send_http_request` (`http/send.rs`) reads what the request inherits under the lock, reads its
files outside it, and sends with `reqwest` on rustls (the `ring` provider the updater already
brings, the system's roots through the platform verifier): ⚠️ **a send never holds the lock**,
or a 30-second request would stall every command.

- **The height is shared between a request and what answers it, from the line between them**
  (`SplitHandleComponent`, `shared/layout/split-handle/`): a separator that takes the focus —
  pointer events, the arrows, `Home`/`End` to either floor — which measures its parent and
  the pane before it, and emits a share it does not keep. The share is the area's, not a
  tab's (`AppSettings.httpRequestShare`, a percentage; the WebSocket log has the same line):
  `0` is « automatic », the request taking what it holds up to 60% as it always did, and it is
  where a double-click or Enter puts the line back. ⚠️ Each side has a floor — the request line
  and its tabs, the status line and a few lines of body — written twice: `floors` in
  `HttpPageComponent` for the line, `min-height` in the stylesheets for a window that shrinks.
- **« Effacer » clears the pane, not the record**: `HttpSendStore.forget`, what closing the tab
  does — the state goes, Rust lets go of the body it kept, and the history keeps the send. A
  failure and a cancelled send stay on screen as an answer does, and are put away the same way.
- **A status is drawn to be read as a signal**: `@mixin status-badge`, twice the fill of a
  tint, a ring in the hue, the text at full strength — `palette.test.mjs` holds that text to
  4.5:1 on the four fills in both themes — and `data-family` (`2xx`…`5xx`) says it to what
  cannot read a colour.
- **What leaves is composed first** (`compose`, tested without a network): the inherited headers,
  its own over them by name, the auth — Basic, Bearer, a key in a header or the query — unless an
  `Authorization` is typed, the body and the `Content-Type` it implies. A URL without a scheme is
  sent over `http://`. A `{{variable}}` no level sets stops it, by name (→ "Variables, and where
  each resolves from").
- **A request names the application**: `User-Agent: DevNotes/<version>` (`send::USER_AGENT`, the
  version read from `Cargo.toml`) unless a `User-Agent` row is written — `reqwest` adds none, and
  many APIs answer 403 to a request without. An enabled row, the request's own or one handed
  down, replaces it; a row **switched off**, in the request or at any level above
  (`Inherited::user_agent_off`), sends none at all — though never at the expense of one a level
  sets, which leaves like any inherited header. `Accept: */*` is written the same way, though
  the client would add it by itself, so that the history and the timeline show it as sent. A
  WebSocket's handshake is composed by the same function and carries both.
- ⚠️ **The redirects are followed by `send`, one request a hop, not by the client**
  (`Policy::none()`). `reqwest` has no jar: followed by it, a cookie set on a 302 — nearly every
  login — was neither kept nor sent to the page it leads to, the jar being filled from the last
  answer's headers alone. Each hop's `Set-Cookie` goes through the jar's rules as it arrives
  (`cookies::received`, then `cookies::apply` on the copy the command read under the lock),
  and each hop is sent the line the jar gives **for its own URL** (`Hop::cookie`); what the
  hops did to the jar comes back beside the answer (`Sending::run`) and is merged under the
  lock afterwards, even when the chain ended on a failure. What the client did is kept in
  `Hop::after`, tested one rule a line: a 301, 302 or 303 becomes a `GET` without its body, a
  307 or 308 sends both again; another host or port gets neither `Authorization` nor a typed
  `Cookie`; a `Location` is read against the URL that answered; a `Referer` names the page
  left, never from `https` to `http`. The delay is the whole chain's (each hop is given what is
  left of it), « Redirections au plus » is counted here, and a cancel aborts the task between
  two hops as anywhere. `Redirect` carries where it came from and what it set, `Cookie::from`
  the hop that set it: the « Cookies » tab says « Posé par », the timeline shows the
  `Set-Cookie` under its redirect.
- **A failure is a code** — the variable, the URL, the name not resolving, refused, TLS, timeout,
  too many redirects, an unreadable file, cancelled — read off reqwest's error and the chain
  under it. ⚠️ `io::Error::source` skips the error it wraps, where rustls puts its own: the
  walk follows `get_ref`.
- **A timeout and a redirect too many carry the value in force, and who set it**
  (`transport::Limit`): no number is written in a translation, which used to state the
  defaults whatever the request was sent with. The delay crosses as `amount` and `unit`, the
  largest SI unit that says it whole (`readable_delay`); the redirects as `count`, a plural.
  `source` — `request`, `folder`, `collection` or `default` — picks the sentence
  (`errorKeyOf`: the sub-key `errors.httpTimeout.<source>`) and `name` is the folder or the
  collection: the Réglages tab shows an inherited value greyed, and its cause is one level up.
  The history keeps those values beside the code (`HistorySummary::failure_params`).
- **A send runs as a task of its own, under an id the front chose** (`HttpSendStore`: the tab's
  key and a counter), which `cancel_http_send` aborts. The answer's text crosses up to 1 MB; the
  bytes, up to 64 MB, stay in Rust under that id, for **Enregistrer dans un fichier**
  (`save_http_response`, staged then renamed), until the tab closes or sends again.
- **`Ctrl+Enter` sends the tab in front**, and **Envoyer** becomes **Annuler** while it waits.
  Below the request, `ResponsePaneComponent` shows the status coloured by its class, the time,
  the size, and the answer in four tabs — or why there is none.
- **A request on its way says so in three places**: a spinner and the time elapsed in the pane,
  a spinner in **Annuler**, and one on its tab. A still sentence made a slow server and a frozen
  window look the same. The count starts at `SendState.startedAt`, the store's and not the
  pane's, so coming back to the tab does not restart it; it ticks only while a send is under
  way, and is `aria-hidden` in a pane that is a live region.

**Reading the answer is Rust's too** (`http/response.rs`). The body's language comes from its
`Content-Type` (or, without one, from reading as JSON); the cookies are the `Set-Cookie`
headers parsed; the exchange is the request as composed. JSON is laid out by **re-indenting its
tokens**, never by re-serialising: `serde_json` would round `12345678901234567890` and write
`1.10` as `1.1`.

- **Corps**: formatted (coloured by the shared `CodeViewerComponent`, plain past 256 KB), raw,
  and for JSON the visualiser's graph and tree — the explorer's store provided by
  `ResponseBodyComponent`, explored only once asked. An image comes back from Rust as a
  `data:` URI (`http_response_image`, 10 MB at most), which the CSP's `img-src` allows.
- **En-têtes**, **Cookies** with their counts, and **Chronologie**: the redirects, then the
  request as it left and the response as it came, as text. Not a DNS, connect and TLS
  breakdown: reqwest measures none.
- **Copier** copies the body as it came; **Enregistrer comme note** opens the tools' dialog with a
  snippet in the body's language, laid out.

The view of an answer is `ResponseViewComponent` (`http/ui/`): the response pane draws it for a
tab's last send, the history for an entry.

**A GraphQL request says what it can before it is sent, and its errors when it is answered.**
One pass over the query (`graphql::scan`, past strings, block strings and comments) reads its
operations with the variables each declares, and the first brace, parenthesis or string that
does not pair, by line and column. `describe_graphql` answers it with each keystroke:

- ⚠️ **Above each box, not under it**: the editor is taller than what the response pane leaves
  of the window, and a line under a box was out of sight — the very thing being fixed. The two
  boxes share one grid, what is said of each in a row of its own that keeps two lines whether
  or not something is said: a line that comes and goes with each brace typed would push the
  text being typed.
- **For the query**, the sign at fault and where. It warns and stops nothing — the server
  stays the judge of the schema; only « Formater » waits for a query that pairs.
- **For the variables**, what they are (« Un objet JSON : une valeur pour chaque `$variable`
  de la requête »), why they do not read, and how they compare with the operation sent — the
  one named, else the first: « Sans valeur » for a variable declared without a default and
  given none, with « Ajouter » (`add_graphql_variables` writes a `null` for each at the end of
  the object **as typed**, its numbers untouched), and the keys the operation does not declare.
- « Formater » on both boxes is Prettier's, as for a snippet.
- **An answer that is errors and no data opens on « Erreurs »** (`ResponseViewComponent.chosen`,
  a `linkedSignal` on the answer): on « Corps » it read `null`, the errors in a tab nothing
  pointed to. With data it opens on the body, the tab's count in red. A badge beside the status
  counts the errors whatever the status: a 200 that carries some is no success.

## The history of what was sent

**Every send that left is written** (`http_history`, migration 15), after the answer and under
the lock again; a request refused before leaving — a `{{variable}}`, a bad URL — and a cancelled
one are not. A failed send is kept with its code. The write never costs the answer: a failure
is logged.

- **Sealed, in two parts**: the summary a list shows (name, URL, method, status, time, size,
  failure) and the record an entry opens (the exchange, and the answer with its body cut to
  256 KB). Only the instant and the request it came from stay in the clear, for the order and
  the retention; `request_id` is `ON DELETE SET NULL`. ⚠️ The method and the status were
  columns of their own until migration 17, which drops them. SQL holds no key to move them
  under: an entry recorded before it reads as a `GET` with no status until the retention lets
  go of it — thirty days at most, on an application nobody runs yet.
- ⚠️ **Secrets are masked before they are sealed**, on both sides of the exchange. Sent
  (`history::mask`): `Authorization` keeps its scheme (`Bearer ••••••••`),
  `Proxy-Authorization` and `Cookie` lose their value, so does the API key, by the name
  `compose` hands on (`Outgoing::secrets`), in a header or the query, and the password of a
  URL's user (`https://ada:••••••••@host`). Answered (`masked_answer`): a `Set-Cookie` keeps its
  name and its attributes, a cookie its name, and every URL the answer names again — where it
  came from, a `Location`, each hop of the redirects — is masked like the one sent. What an
  answer sets is what the next request sends: kept whole, it was the `Cookie` the other side
  masks. The live timeline shows what really left; only the history masks.
- **A secret variable shows by its name once the request left** (#487): `Outgoing.secret_values`
  holds the values of the secrets in force (`Resolver::secrets`), and `send::exchange` — the
  live timeline — writes each as its `{{name}}`, as typed and as a query encodes it
  (`variables::hide`). `history::record_of` does it again over the request and over the whole
  answer — its URL, headers, body, layout, redirects and GraphQL errors — so a server echoing a
  token keeps none in the history. A value under three characters is not looked for. The entry
  also keeps the environment it left with, its name and colour then (`HistorySummary::environment`,
  sealed with the rest), shown on its row. « Rouvrir » puts the `{{name}}` back, which resolves
  again.
- **What the request sent as a secret is masked where the answer says it back**: the token of
  its auth (and the whole header), each cookie value, the API key (`history::sent_secrets`). An
  echo service answering `Authorization: Bearer …` keeps `••••••••` in the history. A note made
  of an answer goes through the same (`http_response_note`: the answer kept under the send's id
  for its secret variables, its exchange for the rest) and says so; the answer shown is left as it came.
- ⚠️ **The limit of the mask**: it knows the secrets a request _declares_. A token typed by
  hand as a parameter or in a body, or one a server answers in its body, is kept as it is —
  sealed like the rest of the record, and shown to whoever opens the entry. A test a secret
  in `http/history.rs`, and one that asserts this limit rather than leaving it to be found.
- **Kept 30 days and 500 entries**, purged as each is written and at launch
  (`history::sweep_at_startup`). « Vider l'historique » asks Rust how many it removes first.
- **A row ends on what tells it from the next.** Fourteen sends to one host read alike, each
  URL cut at its end. Rust answers the URL in two parts (`history::url_parts`: the host, then
  the path and the query) and the row lets the first give way, the second stay; the whole URL
  is the row's `title`. The list is `RailFrameComponent` again — dragged from its edge or moved
  with the arrows, its width an application setting (`historyListWidth`).
- **One send is deleted without being asked, and put back from the bar that follows**
  (`delete_http_history_entry` answers the entry whole, `restore_http_history_entry` writes it
  back under its id and at its instant): no trash and no column for it — what is handed back
  is what the front could read anyway. The offer lasts as long as a note's. « Vider
  l'historique » keeps its confirmation.
- ⚠️ **« Rouvrir » puts a send back onto the request it came from** (`http_history_onto_request`
  → `history::onto`), in that request's **own tab**, as changes not saved: it used to open a
  stranger, a draft with no tie to it. What was sent — method, URL, parameters, headers, body,
  or a GraphQL send read back into its query and variables — goes over what the request holds,
  which keeps its auth, its settings and **every secret**: a header the record holds masked
  takes the request's own row of that name back, never the dots as a value, and one handed
  down today with the value that was sent is no change of the request's. A tab already open
  with changes of its own is asked about first. The request gone, or the send made from a
  draft, it is a draft named after the send and its time; the button says which it will be.
- **Listed by local day** (`by_day`, the offset the notes send), newest first. A draft
  asks Rust for the request rebuilt (`http_history_draft`): the masked values left
  out, and what is written again by itself — the implied `Content-Type`, the application's own
  `User-Agent` and `Accept` (`send::is_default`), which as rows would name this version for
  ever — the parameters read off the URL: a new draft tab, to send again or save into a
  collection.
- The history replaces the workspace while open (`HttpHistoryStore.isOpen`, from the rail's
  foot), and closes for a request opened from the tree. It reads again whenever a send ends
  (`HttpSendStore.sent`).

## A GraphQL request

**A GraphQL request is an HTTP one whose body Rust writes** (`http/graphql.rs`). Its document
carries a `graphql` part — the query, the variables as typed, the operation chosen, and whether
it goes as a GET — read only when the request's kind is `graphql`; `kind` now crosses in the
patch, chosen from the method menu (« GraphQL » beside the methods).

- **Sent as a POST with a JSON body**, or as a GET with `query`, `variables` and
  `operationName` in the query string. ⚠️ The variables are copied into the body as typed
  (`RawValue`), never re-serialised: a number past `f64` would come out rounded. They must be
  a JSON object, or the send fails with `httpGraphqlVariables`.
- **`describe_graphql` reads the document**: its named operations, past strings, comments and
  selections — a menu appears when there are several — and why the variables do not parse.
- **The answer is read apart** (`SentResponse::graphql`): **Corps** lays out `data`, an
  **Erreurs** tab lists the errors with their path and location; **Brut** keeps the whole
  answer.
- `{{variables}}` in the query and the variables resolve like anywhere else, and stop the send
  when nothing sets them. Introspection and completion from the schema are out of scope.

## A WebSocket

**The socket lives in Rust** (`http/websocket.rs`, `tokio-tungstenite` on rustls with the same
platform verifier as reqwest), a task a socket, under an id the front chose
(`HttpSocketsStore`: the tab's key and a counter). The document carries a `websocket` part —
the subprotocols asked for, and the messages kept to send again.

- **Connecting reuses `compose`**: the URL is read as `http(s)` and sent back on `ws(s)`, so the
  headers inherited, the auth and the `{{variable}}` check are a request's. `connect_websocket`
  answers once the handshake did; a refusal crosses as `httpWebsocketRefused` with its
  `status`, the rest as a send's codes.
- **A socket opens on `ws://` or `wss://`, or on a bare host** (`websocket::socket_url`): any
  other scheme is refused before anything is tried (`httpWebsocketScheme`). `https://` used
  to be dialled as `wss://` without a word; it is now said, with its twin on a socket's scheme
  (`twin`) a click away in the log.
- ⚠️ **A failure is read by one function for a request and for a socket** (`send::cause_of`,
  the chain of causes walked whoever built it): a host that does not resolve read « Erreur
  réseau » from a socket and « Le nom d'hôte ne se résout pas » from a request. By its code
  before its words — Windows words its errors in the system's language, and « Hôte inconnu »
  matches no wording (`WSAHOST_NOT_FOUND` and its three neighbours). When « network » is all
  that can be said, the last cause's own words cross as `cause` and are shown after the
  sentence, for a request too.
- **`Ctrl+Entrée` in the message sends the message** (`WebsocketComposerComponent`, which stops
  the key: the page answers it by connecting, whatever holds the focus). On a socket that is
  not open it says « Connectez le WebSocket pour envoyer » and connects nothing; Enter alone
  stays a new line.
- **Closing the tab of a socket that is open or opening asks first**
  (`HttpSocketsStore.isLive`, `CloseRequestDialogComponent`): one dialog, which says the
  unsaved changes too when there are some, never two in a row.
- **What follows comes as events, on one topic** (`WEBSOCKET_EVENT`, its payload generated, like
  `GlobalAction`): opened (with the subprotocol taken), sent, received (cut at 64 KB, a binary
  message only sized), closed, failed. The front listens through `WEBSOCKET_SUBSCRIBER`, a
  token a spec replaces to play events.
- **Writing goes through a channel** to the task, which writes and says so (`sent`) only once
  the frame left. A close asked for ends the task after 3 s whatever the server answers, and
  a server cutting it short still reads as closed.
- ⚠️ **Closing the tab closes the socket, and switching library closes them all**
  (`open_library` calls `Sockets::close_all`): the page reloads, but the tasks are Rust's.
- The lower half is a **log** (`SocketLogComponent`): each event's time, direction and size,
  filterable, the newest 500 kept.

## How a request travels, and the cookie jar

**Transport settings inherit field by field** (`http/transport.rs`): a collection, its folders
and the request each hold a `TransportSettings` whose fields are optional, and
`transport::resolve` lays them over `Transport::default()` (crossing as `DEFAULT_TRANSPORT`)
from the collection down. `compose` resolves them, and `send` reads them: the timeout (never
under 100 ms) is the whole chain's, redirects are followed or not and how many, TLS is verified
or not, the jar is used or not. The Réglages tab (`TransportEditorComponent`) shows beside each unset field
what it takes from above. `settings::inherit` also answers which level set the timeout and the
redirects (`Inherited::limits`, kept off the wire), for the failure that names it. A
WebSocket's handshake waits the same timeout.

**The jar is the library's, sealed whole** (`http_cookies`, `http/cookies.rs`): the domain is
sealed with the rest — which sites one talks to is not for the file to say — so matching
(domain, path, `Secure`, expiry) runs in Rust over the jar read entire, and only `expires_at`
stays clear for the purge. The jar is read under the lock before the send, handed to it as a
copy the hops read and fill (→ "Sending a request, and its answer"), and what they did to it is
written with the history after it; a `Cookie` header typed by hand wins over the jar, for the
host it was typed for.

- **A `Domain` is refused where a browser refuses it** (#705): another site's, a public suffix
  (`co.uk`, `github.io`, a bare top-level domain — the `psl` crate, its list compiled in, about
  0.7 MB of the binary), and any domain above an IP address, which has none. The host itself,
  named, is a host-only cookie, as without the attribute.
- **Of two paths of one length, the older cookie is sent first** (RFC 6265, 5.4): `JarCookie::created`,
  sealed with the rest — nothing in SQL orders on it —, set by an answer a microsecond apart a
  line, and kept by a cookie that replaces it. The jar is read in id order, a random UUID, which
  decided it before.
- **`Expires` is read as RFC 6265, 5.1.1 reads it** (`cookie_date`): tokens, the first time, day,
  month and year found, a two-digit year taken to 1970–2069 — RFC 1123, RFC 850, asctime and
  what servers write between. One that does not read lasts the session.
- **Reading the whole jar under the lock was measured, not optimised**: 0.48 ms at 500 cookies
  (`cookie jar` in `benches/commands.rs`), a third of an `update_note`. A keyed hash of the domain
  in the clear, to read only the candidates, waits for a jar that makes it show.

The manager
(`CookieJarDialogComponent`, from the rail's foot) lists by domain and deletes one, a domain's
or all, the count asked of Rust first.

## HTTP collections in the library

The HTTP client's requests live in collections that belong to the **library**, not to a space
(`http/`, migration `000014`): `http_collections`, `http_folders` nested by `parent_id`, and
`http_requests` in a collection and possibly a folder. Sealed: every name, a request's
**document** — its URL and, ticket by ticket, its parameters, headers, body, auth and settings —
and a collection's or folder's **settings**, what its requests inherit. Each is one JSON document
whose every field is `#[serde(default)]`, so a part added later needs no migration. In the clear:
ids, parents, positions, the request's kind (`http`, `graphql`, `websocket`) and method, instants.

- **One order under a parent.** Folders and requests under the same parent share `position`, so a
  folder can sit between two requests; a move or a copy renumbers the parent it touches, never
  the others. `http_tree` answers the whole tree, built in Rust, requests without their
  document, which `get_http_request` reads when one opens.
- **What goes with a deletion is `ON DELETE CASCADE`** — a collection's folders and requests, a
  folder's subfolders and theirs — and `count_http_contents` says it first. A folder cannot move
  into itself or below itself, nor a request into another collection's folder: both are refused
  as `invalidInput` on `folderId`, rules that need the database (`StorageError::Invalid`).
- **A copy is named by the front** (« (copie) » is a word, never Rust's) and lands right after its
  original, a folder or a collection with everything below it.
- The launch copy and a restore carry them, being in the database; the library export
  (`transfer::Bundle`) does not — a collection travels in a file of its own.
