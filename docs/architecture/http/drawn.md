# HTTP: the area on screen

How the HTTP area is drawn — the rail, the tabs, the request, its pages, the answer — and what the
window asks before unsaved requests are lost. [Home](../README.md)

**In short**

- `ui::http` draws; `state::http` holds the tree, the tabs, the sends, the sockets and the pages.
- Long lists (the rail, the history, the console, the socket log, the runner's report, a body) draw
  only the rows in view.
- A field edits the tab's draft directly; the draft is what is saved, whole.
- Nothing waits in the frame: a send is on the network queue, the tree is a `QueryCell`.

## The rail

`state::http::HttpState` holds the tree, a `QueryCell` over `http_tree` asked again under the
area's own `Revision` (a request renamed does not ask the notes again), read the first time the
area is shown. The rail's shown state and width are the library rail's settings
(`widgets::RailWidth`); `Ctrl+B` is the area's key (`keys::HTTP`).

- `state::http::tree::rail_rows` lays the tree flat once per answer or fold, not per frame, and the
  rail draws the rows in view alone (`widgets::virtual_list`): 8 px a level with a line a level, a
  twisty on a container only, a request after its method in its hue (`http::rail::row::badge_hue`,
  `Badge::short`), its accessible name the method then the name.
- **A row's ⋯** (`http-node-menu`) opens `widgets::menu`; ⚠️ it closes on a click outside or on the
  entry picked, never on any click, or an entry opening a sub-menu would close its own menu.
  Creating and renaming are a field in place (`http::rail::forms`). A deletion asks once Rust has
  counted what goes (`HttpState::ask_delete`), under the row.
- ⚠️ **Each row's `Ui` takes an explicit id** (`UiBuilder::scope_id`), not a salt: a salted
  child's widgets take their ids from its rank, and a row moved with the keys lost its focus.
- **Keys on a focused row**: `F2` renames, `Delete` asks, `Alt` and an arrow move
  (`state::http::moves`: `key_move`, `drop_move`, `refusal`). A move is read back from the tree
  Rust answers (`landing`), marked for `MARK_SECONDS`, scrolled into view and said
  (`http-rail-moved`). Every write bumps the area's revision; one into a folded parent unfolds it.

## The tabs

`state::http::tabs::Tabs` holds the open requests: a `Draft` (name, kind, method, document) beside
what Rust holds, modified while the two differ (`PartialEq`).

- **« New request »**: one click for HTTP, the chevron for GraphQL or a WebSocket. A draft alone
  (`draft-n`) is written nowhere until saved.
- **`Ctrl+S`** writes the draft in front whole (`save_http_request`); typing during the write keeps
  what was typed. A draft's first save asks where it goes (`http::save_request`), creating what is
  missing in one write (`create_http_request_in`); the tab then takes the request's id for its key,
  and what is kept by key follows it (`rekey`).
- **Closing a modified tab asks** (`http::close`: cancel, close without saving, save). The middle
  button closes a tab, as in a browser.
- **A tab is dragged along the strip** (`Tabs::move_to`, an amber bar where it would land; held at
  an end, the strip scrolls), or moved by `Alt` and ← → (`Tabs::nudge`). Each tab is drawn under a
  scope id of its key, so the keys stay on it as it moves.
- ⚠️ **A tab follows every tree read**: a request deleted closes its tab, one moved takes its new
  place, one renamed takes the name in what is saved and in what is edited. The rail's deletion
  question names the open tabs it would close with changes (`tree::requests_under`,
  `Tabs::unsaved_among`).
- The tabs left open, in order, and the one in front are the library's (`notes.http.tabs`),
  written with the folds whenever either changes (`HttpState::remember`).

## The request

`http::request` draws the tab in front: its name, the method (or the kind, where a method would
be), the URL and « Save », the `{{variables}}` it uses as chips, and its parts a tab each.

- **A field edits the draft directly**: its text is the draft's each frame, a change is a
  `DraftEdit` applied at the end of the frame — no buffer of the view's to keep in step.
- **The URL and the parameters' table follow each other** through `query::sync`, called directly
  (D12). The URL's variables are lit from `variables::spans`, in the colour of where each resolves
  from (`http_variables`), red when nothing sets it, amber until Rust has said.
- **`http::request::table`** is the key/value table: a blank row at the end becomes a row once typed
  in; as headers, a row that cannot be sent is marked with why (`header_faults`), `Name: value`
  typed in a name is split (`headers_from_text`), lines pasted fill a row each. The headers sent
  unasked are listed above it (`implied_http_headers`).
- **`http::request::body`**: another kind sets the one left aside, by tab (`state::http::bodies`);
  JSON and plain text share theirs. A multipart row (`http::request::parts`) is a text or a file by
  its path; the dialog opens off the frame (`HttpState::pick_file`), its answer dropped if the body
  changed kind meanwhile.
- **`http::request::graphql`**: two boxes in rows of two cells, so they start on one line. They are
  the text core's `Editor`, the only fields here with a buffer of their own (`TextBoxes`): the
  draft's text wins when the two differ, and what the core rewrites (a format, « Add ») reaches
  them through the draft unless typing moved on (`HttpState::rewrite`). ⚠️ `Ctrl+Enter` in a box
  sends.
- **`http::request::auth`**: the secret half masked until asked for, « Inherited » saying what it
  takes and from where (`inherited_http_settings`, a `QueryCell` on the tab's place).
- **`http::request::transport`**: each unset field shows what it takes; a number is settled once
  its field is left, since a timeout typed digit by digit passes through values the floor would
  raise.
- **`http::variables_table`**: a request's variables, and an environment's.
- **`http::extract`**, « Extract to a variable », from the explorer under an answer: the path, the
  name proposed and whether it reads as a secret are the core's (`extract::body_path`,
  `variable_name_of`, `looks_secret`, called directly). A rule is part of the draft, listed under
  « Scripts » (`http::request::extractions`).
- ⚠️ The embedded faces have no `→` and no fullwidth `＋`, and egui panics on a missing glyph in a
  test: an arrow is an `Icon`, a plus a plain `+`.

## The workspace's pages

`state::http::Page` is what the workspace shows: the open requests, or a page from the rail's foot,
one at a time; a request opened from the rail leaves it.

| Page                                  | Holds                                                                                          |
| ------------------------------------- | ---------------------------------------------------------------------------------------------- |
| environments (`http::environments`)   | the globals and the sets; a table written once the keys rest (`SAVE_AFTER`) and on leaving; a secret shown in one set masked in the next |
| history (`http::history`)             | the sends by local day, beside the entry read through `response::recorded`; a send deleted comes back from the undo bar for `UNDO_WINDOW`; « Reopen » onto its request (`Tabs::open_with`) |
| runner (`http::runner`)               | how and in which order a collection or folder is run, and the report of the last run (`RunSummary`), its console keyed `run:<id>#…` (`runner::run_of`) |

Beside them: `http::cookie_jar` (by domain; a cookie, a domain or all, once Rust has counted),
`http::container_settings` (a collection's or folder's variables, auth, headers, transport, opened
from its row; a folder's « Inherited » reads from its parent), `http::code` (« Generate code »,
the target last chosen kept for the session), `http::environment_picker` at the end of the strip.
`http::modal` frames the area's dialogs; ⚠️ a dialog centres itself again when its height changes,
so a test's pointer settles first.

- Under a protected environment, what could change something waits for a yes under the request line
  (`environments::asks_before_sending`), and the yes goes to the core with the send (`confirmed`).
- A page's writes bump a revision of their own, so a key typed does not read the tree again; a send
  that ends bumps the area's, since an extraction or a script may have written a variable.

## Sending, and the answer

A send leaves on the network queue (`Backend::spawn`) and never holds the db queue.
`state::http::send::Sends` keeps one a tab under a send id fixed at the send (`<key>#<n>`), so a
draft saved meanwhile changes its tab's key, not that; its start is egui's time, so the count
survives leaving the tab. « Send » turns into « Cancel » (`cancel_http_send`); a closed tab or
« Clear » lets Rust forget the body it kept (`forget_http_response`).

- **`http::response`**: the status on a tint of its family (`2xx` green, `3xx` blue, `4xx` amber,
  the rest red), time and size, then the body, headers, cookies and the exchange.
- **The body** is cut into lines once per send and view (`response::body::TextLines`) and drawn by
  rows with a gutter, coloured window by window (`services::highlight::Colouring`): a 785 KB answer
  lays out in under 150 ms, a frame of scrolling under a millisecond. A JSON answer is also explored
  as a graph or a tree — the notes' explorer, without « show in the code »
  (`ExplorerView::with_code(false)`, through `HttpState::explore`); an image is decoded once into a
  texture.
- **The line between request and answer** is `httpRequestShare` (tenths of a percent on screen, a
  percent in the file): automatic, the request takes what it holds up to 60 %; dragged, written once
  let go; a double click or Enter makes it automatic again.
- **A WebSocket's tab** is a composer above a log below (`http::socket_log`).
  `state::http::sockets` keeps where each socket stands and its last `LOG_KEPT` events, under the
  id it was connected with, so an event from a socket replaced since is dropped. Connecting asks as
  a send does under a protected environment.
- **The console** (`http::console`) sits under the answer: `Sends::key_of` finds the tab an event
  names, each tab keeps its last `LINES_KEPT` lines, and `console::secret_segments` sets apart a
  secret written as its `{{name}}`. The Tests part groups results by holder, each a click from its
  script.
- **The scripts** (`http::scripts`): the text core's `Editor` by phase, JavaScript coloured, a menu
  of examples, and for a request the order its scripts run in. A script that stopped before the send
  stands in place of the answer (`ScriptStop::of_params`). « Open the script » marks the line until
  the next edit (`HttpState::script_focus`). Running them is journey 10's: a kittest bench is not
  the binary that hosts them.
- **An answer goes to a file** whole, from Rust, or **to a note** (`http::save_as_note`,
  `state::http::kept`), the core masking what the request sent before the dialog opens
  (`http_response_note`).

## Leaving with requests not saved

A request typed and never saved, or a saved one with changes, does not survive a restart: the tabs
keep only the ids of saved requests. The window **asks before they are lost** (`state::http::leave`,
drawn by `http::leave`, since any area can be the one on screen).

- **Everything that takes the window away asks first** (`AppState::may_close`): « Quit », a library
  opened or created, a backup restored, an update installed. What waits for the answer is a
  `libraries::Goal`. ⚠️ Nothing is asked when no tab is modified: leaving stays instant.
- **One dialog**: how many requests, their names, a sentence for the WebSockets that will be cut,
  then « Cancel », « … without saving » and « Save all », which writes those with a place, then walks
  those never saved through the save dialog; a place not given or a write that fails leaves the
  question standing.
- A hidden window draws nothing, so a quit held for the question brings it up first. A note open
  closes by its own path, which writes its drafts, and the window follows.
