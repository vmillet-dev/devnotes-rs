# HTTP: environments, code and scripts

Environments and globals, where a variable resolves from, the code generated from a request, and
request scripts in a process of their own. [Home](../README.md)

**In short**

- One environment is active for the whole area; the globals are always there.
- A `{{name}}` is resolved by Rust at send, nearest level first; a name nothing sets refuses the
  send.
- « Code » is written by Rust, one module a target, each held by golden files.
- Scripts run in the application started again as a script host (QuickJS), never in the window's
  process.

## Environments and the globals

**A request is sent with one environment, picked for the whole area**: the globals, shared by
every collection, and the environments — Local, Staging, Production — each a set of variables
with a name, one of the folders' five colours and a protection. They are the library's
(`http_environments`, `http/environments.rs`): one row a set, sealed whole, the globals the one
row of their kind. Names are compared in Rust, case aside (`DuplicateEnvironmentName`); a copy
sits right after its original.

- **A variable is a name, a value and a type** — Text, Number, Secret. A table keeps its rows as
  typed; `environments::variable_faults` answers each row's fault (a name a `{{…}}` cannot hold,
  one set twice, a number that does not read), which the table marks, as the headers' table does.
  A secret's value is shown one row at a time.
- **The page** (`http::environments`, `state::http::environments`) replaces the requests while it
  is open, as the history does: the sets on the left, the one chosen on the right. ⚠️ A table is
  written once the keys rest (0.4 s) and on every way out; the rows as typed are a draft shown
  until Rust has written them.
- **The active one is the library's** (`notes.http.environment`), picked at the end of the tab
  strip (`http::environment_picker`); « None » means the globals alone, and is the answer for one
  deleted since.
- ⚠️ **A protected environment asks before anything leaves that is not a `GET`, `HEAD` or
  `OPTIONS`** (`HttpMethod::changes_nothing`), and before a WebSocket opens. The send and the
  socket both ask the same state, so `Ctrl+Enter` cannot go round it. Rust asks again after the
  scripts (below): a method a script changed is refused until confirmed.

## Variables, and where each resolves from

**A `{{name}}` is resolved by Rust when the request is sent, and nowhere else**
(`http/variables.rs`): `send_http_request` and `connect_websocket` read, in a db job, the levels in
force and fill the URL, the parameters, the headers, the body, the auth and the GraphQL query and
variables before `compose`.

| Level (nearest first) | Held in                                                           | Chip colour |
| --------------------- | ----------------------------------------------------------------- | ----------- |
| the request           | `RequestDocument.variables`                                       | green       |
| its folders           | `ContainerSettings.variables` (`Inherited.variables`, nearest first) | teal     |
| its collection        | `ContainerSettings.variables`                                     | blue        |
| the environment       | the active set                                                    | amber       |
| the globals           | the globals' row                                                  | pink        |
| dynamic               | made at the send: `{{$guid}}`, `{{$randomUUID}}`, `{{$timestamp}}`, `{{$isoTimestamp}}`, `{{$randomInt}}` | purple |

- The nearest level wins; a row switched off or marked is left out; a value naming another is
  filled again, eight times at most. A dynamic value is new each place it is written
  (`variables::is_dynamic`); no level can set one, `$` being no letter of a name.
- ⚠️ **Not `notes::placeholder`.** A snippet's `{{field}}` looks alike; the two resolvers never
  meet. The grammar is the same (`[A-Za-z0-9_-]`) and `http::variables::names_in` is the HTTP
  side's only reader.
- **A name nothing sets refuses the send**: `compose` finds the first `{{name}}` left in what
  leaves (`variables::texts`) and answers `HttpVariable` with it. Nothing is sent as typed.
- **The editor asks Rust what each name resolves to** (`http_variables`, the same layers): a chip
  a name under the URL in its level's colour, red when nothing sets it. A chip opens its card
  (`http::request::chips`): from where, the value (a secret masked until « Show »), the levels it
  hides; a name nothing sets offers « Define in … », which opens the environment on a row of that
  name. A send first writes what an environment's table still holds.

## Generating code from a request

**« Code » writes the request for another tool, and Rust writes it** (`http/codegen.rs`,
`generate_http_code`, drawn by `http::code`): the layers a send resolves from, then one shape every
target reads, `CodeRequest` (`request_of`, from `send::written_for_code`: the headers `compose`
writes, less the application's own `User-Agent` and `Accept`; a Basic auth kept apart for each
target to write its way; a multipart's type, whose boundary the tool chooses). One module a
target, each held by golden files (`codegen/golden/<target>-<case>.txt`, rewritten with
`GOLDEN_WRITE=1`, then read before they are kept).

- **Four switches**: resolve the variables (off, every `{{name}}` written as typed); include the
  secrets (off, a secret stays its `{{name}}`; on, written in clear, and asked every time it is
  switched on); on several lines; follow redirects. Rust answers the code, its language, the secrets
  left as variables and the names nothing sets, which the dialog lists — each name a parameter,
  never inside a translated sentence.
- **A target that cannot fully write the request says so by a code** (`CodeNotice`): wget sends no
  multipart, nor do Java's client and `URLSession` (`CodeTarget::sends_multipart`).
- **The targets**: shell ones (cURL, wget, HTTPie, PowerShell…); JavaScript and TypeScript sharing
  `codegen/javascript.rs` (`fetch`, axios, undici under Node, Angular's `HttpClient` in a browser);
  and Python's requests and httpx, Go, Rust's reqwest, Java, Kotlin's OkHttp, C#, PHP's Guzzle,
  Ruby, Swift, Dart, Elixir's Req, each writing its own literals (`codegen/source.rs`). A program
  is laid out whatever « several lines » says: the switch only cuts a command line.
- **The list is matched exhaustively** on `CodeTarget` in the interface, so a target added in Rust
  does not compile until it is named. Proper names are not translated.
- « Save as a snippet » opens the save-as-note dialog with the code, its language and `http` as
  its tag.

## Request scripts, in a process of their own

**A script is JavaScript run by QuickJS in a script host: the application started again**
(`http/scripts/`). The application's own process holds the library's key and every note; an engine
bug there would reach them. So `ScriptProcess::start` (`process.rs`) launches the current
executable with `--script-host`, which `main` reads **before anything else** (no window, no
instance, no library, no log), its environment cleared but for what loads the executable. The host
(`child.rs`) reads one JSON message a line on its standard input and answers on its output.

- **One host for one request**, given a phase at a time (`Job`): before the send, then after it —
  the second reads what the first left in `pm.variables`. A phase has `PHASE_TIME` (30 s), its sends
  included: past it QuickJS's interrupt handler stops the script (`FailureKind::Timeout`), and 2 s
  later the application kills the host. 128 MB of heap; an 8 MB stack limit on a 16 MB thread (Ajv
  needs more than a megabyte).
- **The engine** (`engine.rs`) compiles each script as the body of an async function under its own
  name (`script-3`), so a stack names the script and the line, and a top-level `await` reads. It
  drives the promises' jobs, then the prelude's timers, until the phase settles; a wait nothing can
  end is said rather than waited for. Timers due together fire by deadline, then by creation.
- **The API is the prelude's** (`prelude.js`, over four natives: `call`, `log`, `random`,
  `module`): `req`, `res`, `env`, `test`, `expect`, `console`, the timers, and Postman's `pm`
  (request, response, environment, globals, collection variables, variables, iteration data,
  cookies, `sendRequest`, `execution`) with its older names (`tests[…]`, `postman.*`,
  `responseBody`, `xml2Json`…). `pm.visualizer`, `pm.require` and `pm.vault` have nothing behind
  them and say so.
- **`expect` is chai's, with Jest's words on the same object** (`toBe`, `toEqual`, `toContain`,
  `toMatch`, `.not`…) and Postman's response assertions (`pm.response.to.have.status(200)`).
- **`env.set` and `env.secret` write the active environment**, the globals with « None »; a phase
  answers what it wrote (`VariableWrite`), the request as changed (`ScriptRequest`, written back by
  `ScriptRequest::onto`), its tests and its failure.
- **`require` is a list compiled in** (`libraries.rs`): lodash, moment, chai, crypto-js, uuid, Ajv,
  tv4, xml2js, cheerio, csv-parse, and Node's assert, buffer, events, path, punycode, querystring,
  stream, string_decoder, timers, url, util as browser polyfills — about 1 MB, each evaluated on its
  first `require`. Bundled by `crates/engine/sandbox/build.mjs` from its own `package.json` into the
  committed `sandbox/dist/` (with a manifest and the licences, which `libraries::tests` holds); the
  security workflow audits it and fails when a rebuild changes it. `fs`, `child_process`, `net`
  answer `MODULE_NOT_FOUND`.
- ⚠️ **The network is the application's, not the script's** (`network.rs`): `pm.sendRequest` and
  `pm.cookies.jar()` are calls the host makes and waits for, composed with nothing inherited, sent
  by `send::alone` with the request's transport, on the jar copy that send works on; not written in
  the history. Under a protected environment nobody confirmed, a send that changes something is
  refused (`HttpScriptProtected`).
- ⚠️ **An imported script runs with the person's secrets and the network**: the import review lists
  the scripts a collection carries before anything is written.

### Around a send

A request, a folder and a collection each hold `RequestScripts` (`before`, `after`, `tests`),
sealed with what carries them. `Around::of` (`around.rs`) lists what one send runs: before it, the
collection's, each folder's, then the request's; once answered, the other way round; a blank one is
skipped. A send is a `Flight` (`http/flight.rs`), one host for both phases (`session.rs`):

- What it inherits, the variables' levels and a copy of the jar are read in a db job; a phase runs on
  a blocking thread. « Cancel » kills the host and answers `HttpCancelled`.
- What a phase wrote is kept at once (`keep_writes`: the environment, the globals, the collection's
  variables) and laid over the levels in memory, so the send resolves from it.
- ⚠️ **A file a script asks to send waits for a yes, path by path** (`SendRequest.files`): a file
  the scripts added, or one `pm.sendRequest` names. Refused, the send answers `HttpScriptFile` and
  the pane asks « Send the file ». Every file read is capped at `SENT_FILE_MEGABYTES` (64).
- **A script before the send that fails keeps the request in**: `HttpScript` carries how, whose
  script (`level`, `name`), the `line` and — for a throw or a syntax error — the script's message.
  `skipRequest()` is `HttpScriptSkipped`. Nothing is written in the history.
- **The phase after runs on an answer only**; what stops it shows above the answer, which stays.
  **The tests are a third script** run after the scripts after the answer, request › folder ›
  collection; each result names its holder and the failing line (`TestResult::placed`), secrets
  written as their `{{name}}`, and is kept with the history entry.
- **An extraction is a rule, not a script** (`RequestDocument.extractions`, offered by « Extract to
  a variable », `http::extract`): after the tests, `extract::extract` reads a path of the JSON body
  (`body.access_token`, `body.items[0]`) into the active environment; a path that leads nowhere
  leaves the variable and is said. A variable a send writes carries `filled_by`, which the
  environment page shows (« filled by Login »).
- **The console is events** (`http/console.rs`, `EngineEvent::Console`): each line as it goes — the
  request leaving, its answer, a phase's logs and sends, the tests that failed, what stopped — under
  the send's id, each secret written as its name. The interface keeps them per tab for the session
  (`state::http::console`, `LINES_KEPT`, 500), folded under the answer.
- **A run is sends, not a history** (`http/runner.rs`, `run_http_collection`; `http::runner`): the
  requests under a collection or a folder in the order set, each a `Flight` with no history entry
  and, unless the variables are kept, writing into the run's `overlay`. A data file (CSV, or a JSON
  array) is an iteration a row (`pm.iterationData`). `pm.execution.setNextRequest` jumps by name,
  `null` ends the run. Each step is `EngineEvent::Run`; `cancel_http_run` cancels the send under way
  and the delay. The order is kept with the container (`save_http_run_order`, `http_run_order`).
  A protected environment is asked once, counting the requests that could change it.
- ⚠️ A test's executable is its harness, not the application: the engine's tests point the hosts at
  the `script-host` binary of `crates/engine/src/bin` (`CARGO_BIN_EXE_script-host`).

On screen, the Scripts tab of a request and the scripts of a folder or collection are one editor
(`http::scripts`), the snippets' code editor; « Open the script » goes to the request's tab, or to
the container that holds the script, on the line that stopped.
