# HTTP: environments, code and scripts

Environments and globals, where a variable resolves from, the code generated from a request, and request scripts in a process of their own. [Home](../README.md)

## Environments and the globals

**A request is sent with one environment, picked for the whole area** (#485): the globals,
shared by every collection, and the environments — Local, Staging, Production — each a set of
variables with a name, one of the folders' five colours and a protection. They are the
library's, beside the collections (`http_environments`, migration 18, `http/environments.rs`
and its `store.rs`): one row a set, the document sealed whole, the globals the one row of
their kind. Names are compared in Rust, case aside (`duplicateEnvironmentName`); a copy is
named by the front and sits right after its original, secrets included.

- **A variable is a name, a value and a type** — Text, Number, Secret. A table keeps its rows
  as typed; `environments::variable_faults` answers each row's fault (a name a `{{…}}` cannot hold,
  one set twice in the table, a number that does not read), the table marks it and says why,
  as the headers' table does. A secret's value is a password field, shown one row at a time.
- **The page is the workspace's, as the history is** (`HttpWorkspaceStore.page`: requests,
  history or environments, one at a time; a request opened from the tree leaves either). The
  globals first, then each environment with its counts; the one shown on the right, its name
  written on leaving the field. ⚠️ Its table is written once the keys rest
  (`VARIABLES_SAVE_MS`) and on every way out (`HttpEnvironmentsStore.flush`): the rows as
  typed are a draft keyed by the set, shown until Rust has written them.
- **The active one is the library's preference** (`devnotes.notes.http.environment`), picked
  at the end of the tab bar (`EnvironmentPickerComponent`), « Aucun » meaning the globals alone
  — and the answer for one deleted since.
- ⚠️ **A protected environment asks before anything but a `GET`, a `HEAD` or an `OPTIONS`
  leaves, and before a WebSocket opens** (`asksBeforeSending`, the front's alone: Rust sends
  what it is given). `HttpSendStore.send` and `HttpSocketsStore.connect` both ask
  `HttpEnvironmentsStore.mayLeave`, so `Ctrl+Enter` cannot go round it; the question is a line
  under the request's, the rail's idiom for a deletion, its one red the button.

## Variables, and where each resolves from

**A `{{name}}` is resolved by Rust when the request is sent, and nowhere else** (#486,
`http/variables.rs`): `send_http_request` and `connect_websocket` read, under the lock, the
levels in force — the request's own variables (`RequestDocument.variables`), its folders' and
its collection's (`ContainerSettings.variables`, laid nearest first in `Inherited.variables`),
the environment the front names (`environmentId`; one gone since counts as none), the globals
— and fill the URL, the parameters, the headers, the body, the auth and the GraphQL query and
variables before `compose`. The nearest level wins; a row switched off or one its table marks
is left out; a value naming another is filled again, eight times at most.

- ⚠️ **Not `notes::placeholder`.** A snippet's `{{field}}` looks alike; the two resolvers never
  meet. The grammar is the same — `[A-Za-z0-9_-]` — and `http::variables::names_in` is the
  HTTP side's only reader, header names judged by `as_letters` included.
- **A name nothing sets refuses the send** (fork C): `compose` finds the first `{{name}}` left
  in what `variables::texts` lists — what leaves, nothing that does not — and answers
  `httpVariable` with it. Nothing is sent as typed.
- **The editor asks Rust what each name resolves to** (`http_variables`, the same layers and
  texts as a send): a chip a name under the URL, in the colour of its level — the request
  green, a folder teal, the collection blue, the environment amber, the globals pink, red when
  nothing sets it — and the URL's copy in the same hues. Pointed at or focused, a chip opens its
  card (`http::request::chips`, kept open while the pointer is on it), which says from where, the value (a secret's masked until « Afficher », masked again once left) and the
  levels it hides; a name nothing sets offers « Définir dans … », which opens the environment
  — the globals with none — on a row of that name. The answer is asked again when the request,
  its place, the environment or a set changes, the last one kept while the next is read.
- A send first writes what an environment's table still holds (`HttpEnvironmentsStore.flush`):
  it resolves from what Rust has.
- **`{{$guid}}`, `{{$randomUUID}}`, `{{$timestamp}}`, `{{$isoTimestamp}}` and `{{$randomInt}}` are
  made at the send** (`variables::is_dynamic`), a new value each place one is written; no level
  can set one, `$` being no letter of a name. The editor's chip says so in the purple of
  `VariableScope::Dynamic`. The `$random…` names that invent people, places or words are not
  among them: each would be a list to compile in.

## Generating code from a request

**« </> Code » writes the request for another tool, and Rust writes it** (#488,
`http/codegen.rs`, `generate_http_code`): the same layers a send resolves from, then one
shape every target reads — `CodeRequest`, built by `request_of` from what a send would write
(`send::written_for_code`: the headers `compose` writes, but the application's own
`User-Agent` and `Accept` — the program names itself —, a Basic auth kept apart for each
target to write its own way, and a multipart form's type, whose boundary the tool chooses) —
and one module a target, each held by golden files (`codegen/golden/<target>-<case>.txt`,
written again with `GOLDEN_WRITE=1`, then read before they are kept).

- **The four switches**: « Résoudre les variables » (off, every `{{name}}` is written as typed),
  « Inclure les secrets » — off, a secret is resolved by none of the layers and stays its
  `{{name}}`; on, it is written in clear, and the dialog asks every time it is switched on —,
  « Sur plusieurs lignes » and « Suivre les redirections ». Rust answers the code, its language,
  the secrets left as variables and the names nothing sets: the dialog says them, each name as
  a parameter, never inside a translated sentence (Transloco would empty it).
- **A target Rust cannot fully write says so by a code** (`CodeNotice`): wget sends no multipart
  form.
- **The JavaScript and TypeScript targets** (#489) share `codegen/javascript.rs` — strings (a
  template literal for a text of several lines, so a JSON body stays laid out), bare or quoted
  keys, object literals. `fetch`, axios and undici run under Node and read a file with
  `openAsBlob`; Angular's `HttpClient` runs in a browser, which reads no path: a file part is a
  `File` the code declares. A program is laid out whatever « Sur plusieurs lignes » says — the
  switch only cuts a command line, and is greyed for the others.
- **The twelve others** (#490) — Python's requests and httpx, Go's net/http, Rust's reqwest, Java's
  `HttpClient`, Kotlin's OkHttp, C#'s `HttpClient`, PHP's Guzzle, Ruby's `Net::HTTP`, Swift's
  `URLSession`, Dart's http, Elixir's Req — each write their own literals (`codegen/source.rs`:
  Kotlin escapes `$`, Elixir `#{`, PHP and Ruby take single quotes). Java's client and
  `URLSession` build no multipart body, as wget does not (`CodeTarget::sends_multipart`), and
  Ruby's `Net::HTTP` and `URLSession` follow redirects as they do whatever is asked. Kotlin, Ruby,
  Swift, Dart and Elixir joined the snippet languages (fork E), each with a scorer and a corpus
  snippet, so the code is saved in its language.
- **The list is the front's** (`CODE_TARGETS`, a `Record` on the generated `CodeTarget`, so a
  target added in Rust breaks the build until it is named), grouped and filtered on its name and
  library — the tools' catalogue's exception. Names like cURL or PowerShell are proper names and
  are not translated.
- **« Enregistrer comme snippet »** opens the save-as-note dialog with the code, its language
  (`sh`, `ps1` — PowerShell joined the languages for it, chosen and never detected) and `http`
  proposed as its tag.

## Request scripts, in a process of their own

**A script is JavaScript run by QuickJS in a script host: the application started again**
(#492, `http/scripts/`). The WebView cannot run it — its CSP forbids `eval`, and should — and the
application's own process holds the library's key and every note: an engine bug there reaches
them. So `ScriptProcess::start` (`process.rs`) launches `current_exe()` with
`--devnotes-script-host`, which `main` reads **before Tauri** (no window, no single instance, no
library), its environment cleared but for what loads the executable (`SystemRoot`,
`LD_LIBRARY_PATH`). The host (`child.rs`) reads one JSON message a line on its standard input and
answers on its standard output.

- **One host for one request**, given a phase at a time (`Job`, `model.rs`): before the send,
  then after it — the second reads what the first left in `pm.variables`. A phase has
  `PHASE_TIME` (30 s), its sends included: past it QuickJS's interrupt handler stops the script
  (an endless loop ends as `FailureKind::Timeout`, never as a frozen window), and 2 s later the
  application kills the host, which is never given another phase. 128 MB of heap; QuickJS's
  stack limit is 8 MB on a 16 MB thread — Ajv's schema compiler needs more than the default
  megabyte.
- **The engine** (`engine.rs`) compiles each script as the body of an async function under its
  own name (`script-3`), so a stack names the script and the user's line, and an `await` reads at
  its top level. It then drives the phase: the promises' jobs, then the prelude's timers
  (`nextTimer`, `fireTimers`), until the phase's promise settles; a wait nothing can end — no job,
  no timer — is said rather than waited for. Timers due together fire by deadline, then by
  creation, as in Node: Windows wakes a 5 ms sleep about 15 ms later, so several are often due at
  once.
- **The API is the prelude's** (`prelude.js`, JavaScript over four natives: `call`, `log`,
  `random`, `module`): `req`, `res`, `env`, `test`, `expect`, `console`, the timers, and
  Postman's `pm` (request, response, environment, globals, collection variables, variables,
  iteration data, cookies and their jar, `sendRequest`, `execution`) with its older names
  (`tests[…]`, `postman.*`, `responseBody`, `xml2Json`…). `pm.visualizer` draws nothing and says
  so; `pm.require` and `pm.vault` have nothing behind them.
- **`expect` is chai's, with Jest's words on the same object** (`toBe`, `toEqual`, `toContain`,
  `toMatch`, `toHaveProperty`…, `.not` included) and Postman's response assertions
  (`pm.response.to.have.status(200)`, `.be.ok` for a response only). A failure carries what was
  expected and what came, written by the prelude (a text quoted, the rest as JSON).
- **`env.set` and `env.secret` write the active environment, the globals with « Aucun »**; a
  phase answers what it wrote (`VariableWrite`), the request as changed (`ScriptRequest`, Postman's
  shape — `ScriptRequest::onto` writes it back, a method Rust does not send refused by name), its
  tests and its failure.
- **`require` is a list compiled in** (`libraries.rs`): lodash, moment, chai, crypto-js, uuid,
  Ajv, tv4, xml2js, cheerio (its slim build), csv-parse, and Node's assert, buffer, events, path,
  punycode, querystring, stream, string_decoder, timers, url, util as their browser polyfills —
  about 1 MB, each evaluated on its first `require`. They are bundled by
  `crates/engine/sandbox/build.mjs` from its own `package.json` (not the application's: none of it
  reaches the WebView) into `sandbox/dist/`, which is committed with a manifest and the
  libraries' licences; `libraries::tests` holds the table to the manifest. Dependabot watches
  that folder, and the Script libraries job of `security-npm.yml` audits it and fails when a
  rebuild changes `dist/`. Node's modules are
  left out of the other bundles, so one copy serves them all. Nothing else is found: `fs`,
  `child_process`, `net` answer `MODULE_NOT_FOUND`.
- ⚠️ **The network is this process's, not the script's** (`network.rs`): `pm.sendRequest` and
  `pm.cookies.jar()` are calls the host makes and waits for. A send is composed by `compose`
  with nothing inherited, sent by `send::alone` with the transport of the request carrying the
  script, on the copy of the jar that request's send works on; what it did to the jar joins the
  changes merged under the lock afterwards, and it is not written in the history. On a protected
  environment nobody confirmed, a send that is not a `GET`, `HEAD` or `OPTIONS` is refused
  (`httpScriptProtected`), and the script's `Error` says so.
- ⚠️ **An imported script runs with the user's secrets and the network**: the import review
  (#618) lists the scripts a collection carries before anything is written.

**Around a send** (#493). A request, a folder and a collection each hold `RequestScripts`
(`before`, `after`), sealed with the document or the settings that carry them. `Around::of`
(`around.rs`) lists what one send runs: before it leaves the collection's script, each folder's,
then the request's; once answered, the other way round; a blank one is not run.
`send_http_request` is a `Flight` (`http/flight.rs`; a run's steps in `http/collection_run.rs`), one host for both phases (`session.rs`):

- What it inherits, the levels it resolves from, the environment and a copy of the jar are read
  under the lock; the phase runs on a blocking thread, the lock free. « Annuler » kills the host
  (`Sending::watch`) and answers `httpCancelled`.
- What a phase wrote is kept under the lock at once (`keep_writes`: the active environment,
  the globals, the collection's variables — a run's data row is none of them) and applied to the
  levels in memory, so the send resolves from it. `pm.variables` as the phase before left them
  is the nearest level. `ScriptRequest::onto` writes back what the script changed.
- ⚠️ **Rust asks the protected environment's question again after the script**: the front asked
  about the method it saw; one the script made a change, unconfirmed, is `httpScriptProtected`
  (`method`, `environment`), and the pane asks with « Envoyer quand même », which sends again,
  scripts included, with `confirmed`.
- ⚠️ **A file a script asks to send waits for a yes, path by path** (`SendRequest.files`): a
  `file` body or a file part the scripts before the send added — compared with what the
  request's own rows read, variables resolved before any script — and any file a
  `pm.sendRequest` names. Refused, the send answers `httpScriptFile` (`path`) and the pane asks
  « Envoyer le fichier », which sends again with that path added to the ones already allowed.
  A collection run asks nothing halfway: the step fails. Every file a send reads is capped at
  `SENT_FILE_MEGABYTES` (64), checked before it is read (`httpFileTooLarge`).
- A script before the send that fails keeps the request in: `httpScript` carries how
  (`failure`), whose script (`level`, `name`, `owner`), the `line` and — for a throw or a syntax
  error only — the script's own `message`. `skipRequest()` is `httpScriptSkipped`; a method Rust
  does not send, `httpScriptMethod`. Nothing is written in the history: nothing left.
- The phase after runs on an answer only; what stops it is `SentResponse.scripts.failure`,
  shown above the answer, which stays. **The tests are a third script** (`RequestScripts.tests`,
  #494) run in that phase after the scripts after the answer, request › folder › collection; a
  `pm.test` in a script after the answer counts too. `TestResult::placed` names whose test it
  is and the line of code that failed, as written; secrets are written as their `{{name}}`, and
  the results are kept with the history entry. The response's Tests tab groups them by holder. The console's lines cross once, each secret in force
  written as its `{{name}}`; `history::record_of` drops them. `scripts.wrote` makes the front
  read the environments and the settings again; a script error does too.
- **An extraction is a rule of the request, not a script** (`RequestDocument.extractions`,
  #495): after the scripts and the tests, `extract::extract` reads its path from the JSON body —
  `body.access_token`, `body.items[0]`, `body['a key']`, the response explorer's own way of
  writing a path from `body` — and the value goes into the active environment, the globals with
  « Aucun ». A path that leads nowhere leaves the variable as it was and is said in
  `scripts.extracted`. Every variable a send writes, by a rule or by `env.set`, carries
  `filled_by` — the request's id and name —, which the environment page shows as « remplie par
  Login » and opens. The response explorer's right-click menu and its selection panel offer
  « Extraire vers une variable… » on an answer only (`extractable`).
- **The console is events, not an answer** (`http/console.rs`, #497): a `Flight` says each
  line as it goes — the request leaving and its answer or failure, a phase's logs and
  `pm.sendRequest`s in the order they happened, the tests that failed, what stopped, an
  extraction that led nowhere — as `HTTP_CONSOLE_EVENT`, under the send's id, so a script that
  stops the send still has its logs shown. Each secret in force is written as its name and an
  auth or a cookie header masked (`history::shown`); the phase after is said once the
  extractions ran, so a value one makes a secret is hidden in what was logged before. The front
  keeps them per tab for the session (`HttpConsoleStore`, 500 lines, never written), folded
  under the answer until unfolded; its height is the application's (`httpConsoleShare`).
- **A run is sends, not a history** (`http/runner.rs`, `run_http_collection`, #496): the
  requests under a collection or a folder, in the order the page set, one after the other, each a
  `Flight` with `record` off — no history entry — and, when the variables are not kept,
  `persist` off: what its scripts and extractions write lives in the run's `overlay`, laid over
  the levels each next request reads. A data file (`read_data`: a CSV with its header, or a JSON
  array of objects) is an iteration a row, the row `pm.iterationData` and the nearest level.
  `pm.execution.setNextRequest` goes to the request of that name, `null` ends the run; a skipped
  request neither fails nor stops it. Each step is `HTTP_RUN_EVENT` (`Started`, `Ended` with its
  `RunResult`, `Finished`); `cancel_http_run` cancels the send under way and the delay. The lock is
  taken for the tree and each request read, never across a send. Its console lines are under
  `run:<id>#…`, one console for the run. A protected environment is asked once by the page,
  counting the requests that could change it; the yes is the run's `confirmed`.
- **The order the page sets is kept with the collection or the folder** (`run_order` in its
  `ContainerSettings`, `save_http_run_order` at each move or tick): `http_run_order` answers it
  less the requests gone since, then those added since in the tree's order (`runner::run_order`).
  The runner reads it on « Exécuter… » and again when the tree changes. The settings dialog does
  not hold it: `save_http_settings` keeps the stored one.
- ⚠️ A test's executable is its harness, not the application: `process::host_from` points the
  hosts at `CARGO_BIN_EXE_devnotes` (`tests/commands/http_scripts.rs`).

On screen, the Scripts tab and the settings dialog's section are one `ScriptEditorComponent`
(`http/ui/`), the snippets' code editor rendered without being owned. « Ouvrir le script »
goes through `HttpScriptFocusStore`: the request's own tab, or the settings of the folder or
collection that holds the script (`HttpCollectionsStore.settingsOpen`), on the line that stopped.
