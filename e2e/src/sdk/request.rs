use egui::accesskit::Node;

use super::{App, Shortcut};
use crate::driver::{Tree, said};

/// The request open: its address, its parts, and what is done with it.
pub struct Request<'a>(pub(super) &'a mut App);

/// A method of the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
}

/// How a request authenticates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Auth<'a> {
    Inherited,
    Basic { name: &'a str, password: &'a str },
    Bearer(&'a str),
    ApiKey { name: &'a str, value: &'a str },
}

/// A body, as it is written in its part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Body<'a> {
    Json(&'a str),
    /// A field and its value.
    Form(&'a str, &'a str),
    /// A field and its value, then a field that is the file answered to the dialog.
    Multipart((&'a str, &'a str), &'a str),
    /// The file answered to the dialog.
    File,
}

/// When a script runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Script {
    Before,
    After,
    Tests,
}

impl Request<'_> {
    /// Types over the request's name.
    pub fn type_name(&mut self, name: &str) {
        self.0.replace("http-request-name", "the request's name", name);
    }

    /// Types an address over the one written.
    pub fn type_url(&mut self, url: &str) {
        self.0.replace("http-url", "the address", url);
        self.expect_url(url, "the address is typed");
    }

    /// Types at the end of the address.
    pub fn add_to_url(&mut self, words: &str) {
        self.0.take_keyboard("http-url", "the address");
        self.0.press(Shortcut::LineEnd);
        self.0.type_text(words);
    }

    /// Chooses a method.
    pub fn choose_method(&mut self, method: Method) {
        self.0.click("http-method", "the method's menu");
        match method {
            Method::Get => self.0.click("http-method-0", "« GET »"),
            Method::Post => self.0.click("http-method-1", "« POST »"),
        }
    }

    /// Ticks or unticks a parameter, counted from 0.
    pub fn flip_param(&mut self, n: usize) {
        self.go_to("params");
        self.0.click_nth("http-kv-enabled", n, "the parameter's box");
    }

    /// Types a header as it is read, « Name: value », in the first row.
    pub fn type_header(&mut self, header: &str) {
        self.go_to("headers");
        self.0.fill_nth("http-kv-key", 0, "the header's name", header);
    }

    /// Chooses how it authenticates.
    pub fn choose_auth(&mut self, auth: Auth<'_>) {
        self.go_to("auth");
        self.0.click("http-auth-kind", "the auth's menu");
        match auth {
            Auth::Inherited => self.0.click("http-auth-kind-0", "« Inherited »"),
            Auth::Basic { name, password } => {
                self.0.click("http-auth-kind-2", "« Basic »");
                self.0.replace("http-auth-username", "the name", name);
                self.0.replace("http-auth-secret", "the password", password);
            }
            Auth::Bearer(token) => {
                self.0.click("http-auth-kind-3", "« Bearer »");
                self.0.replace("http-auth-secret", "the token", token);
            }
            Auth::ApiKey { name, value } => {
                self.0.click("http-auth-kind-4", "« API key »");
                self.0.replace("http-auth-key-name", "the key's name", name);
                self.0.replace("http-auth-secret", "the key's value", value);
            }
        }
    }

    /// Shows the auth's secret, or hides it again.
    pub fn flip_secret(&mut self) {
        self.go_to("auth");
        self.0.click("http-auth-reveal", "the secret's eye");
    }

    /// Writes a body.
    pub fn type_body(&mut self, body: Body<'_>) {
        self.go_to("body");
        match body {
            Body::Json(text) => {
                self.0.click("http-body-kind-1", "« JSON »");
                self.type_over("http-body-text", "the body", text);
            }
            Body::Form(key, value) => {
                self.0.click("http-body-kind-3", "« Form »");
                self.0.fill_nth("http-kv-key", 0, "the field's name", key);
                self.0.fill_nth("http-kv-value", 0, "the field's value", value);
            }
            Body::Multipart((key, value), file) => {
                self.0.click("http-body-kind-4", "« Multipart »");
                self.0.fill_nth("http-part-key", 0, "the part's name", key);
                self.0.fill_nth("http-part-value", 0, "the part's value", value);
                self.0.fill_nth("http-part-key", 1, "the next part's name", file);
                self.0.click_nth("http-part-kind", 1, "the next part's kind");
                self.0.click("http-part-choose", "the button that chooses its file");
            }
            Body::File => {
                self.0.click("http-body-kind-5", "« File »");
                self.0.click("http-body-choose", "the button that chooses the file");
            }
        }
    }

    /// Writes a script, over what it held.
    pub fn type_script(&mut self, script: Script, code: &str) {
        self.show_script(script);
        self.type_over("http-script-code", "the script", code);
    }

    /// Shows a script.
    pub fn show_script(&mut self, script: Script) {
        match script {
            Script::Before => {
                self.go_to("scripts");
                self.0.click("http-script-phase-0", "« Before the request »");
            }
            Script::After => {
                self.go_to("scripts");
                self.0.click("http-script-phase-1", "« After the response »");
            }
            Script::Tests => self.go_to("tests"),
        }
    }

    /// Writes a GraphQL query.
    pub fn type_query(&mut self, query: &str) {
        self.go_to("query");
        self.type_over("http-graphql-query", "the query", query);
    }

    /// Adds the variables the query lacks.
    pub fn add_missing_variables(&mut self) {
        self.0.click("http-graphql-add", "« Add »");
    }

    /// Sends it, Ctrl+Enter, whatever comes of it: the last answer is cleared before.
    pub fn send(&mut self) {
        if self.0.tree().has("http-response-clear") {
            self.0.click("http-response-clear", "« Clear »");
            self.0
                .expect("the last answer is cleared", |tree| tree.has("http-response-idle"));
        }
        self.0.press(Shortcut::Send);
    }

    /// Sends it to an address.
    pub fn send_to(&mut self, url: &str) {
        self.type_url(url);
        self.send();
    }

    /// Cancels the send under way.
    pub fn cancel_send(&mut self) {
        self.0.expect("the send is under way", |tree| tree.has("http-response-sending"));
        self.0.click("http-send", "« Cancel »");
    }

    /// Saves it, Ctrl+S.
    pub fn save(&mut self) {
        self.0.press(Shortcut::Save);
        self.0.expect("the request is saved", |tree| tree.is_disabled("http-save"));
    }

    /// Saves a draft, Ctrl+S, under a name, in the first place offered.
    pub fn save_as(&mut self, name: &str) {
        self.0.press(Shortcut::Save);
        self.0.replace("http-save-name", "the request's name", name);
        self.0.click("http-save-submit", "« Save »");
        self.0.expect("the request is saved", |tree| {
            !tree.has("http-save-dialog") && tree.is_disabled("http-save")
        });
    }

    /// Answers yes to the question of a protected environment.
    pub fn send_anyway(&mut self) {
        self.0.click("http-protected-send", "the yes");
    }

    /// Answers no to the question of a protected environment.
    pub fn do_not_send(&mut self) {
        self.0.click("http-protected-cancel", "« Cancel »");
        self.0.expect("the question goes", |tree| !tree.has("http-protected-confirm"));
    }

    /// Points at a variable the request uses: its card.
    pub fn point_at_variable(&mut self, name: &str) {
        let written = format!("{{{{{name}}}}}");
        let place = self.0.place("the variable under the address", |tree| {
            let mut chips = tree.all("http-used-variable").into_iter();
            chips.find(|chip| said(chip) == written).and_then(Node::bounds)
        });
        self.0.move_over(place);
    }

    /// Shows the secret of the card pointed at.
    pub fn reveal_variable(&mut self) {
        self.0.click("http-used-variable-reveal", "« Show »");
    }

    /// *Set in…*, on the card of a variable set nowhere.
    pub fn define_variable(&mut self) {
        self.0.click("http-used-variable-define", "« Set in… »");
        self.0.expect("where it goes is shown", |tree| tree.has("http-environments"));
    }
}

impl Request<'_> {
    /// The address reads so.
    pub fn expect_url(&mut self, url: &str, says: &str) {
        self.0
            .expect(says, |tree| tree.find("http-url").and_then(Node::value) == Some(url));
    }

    /// The parameters are these, whether they are sent or not.
    pub fn expect_params(&mut self, names: &[&str], says: &str) {
        self.0.expect(says, |tree| {
            let mut keys = values(tree, "http-kv-key");
            // The last row is the one to come.
            keys.pop();
            keys == names
        });
    }

    /// The first header is this, split into its two cells.
    pub fn expect_first_header(&mut self, name: &str, value: &str, says: &str) {
        self.0.expect(says, |tree| {
            values(tree, "http-kv-key").first().map(String::as_str) == Some(name)
                && values(tree, "http-kv-value").first().map(String::as_str) == Some(value)
        });
    }

    /// The auth is inherited, and says from where.
    pub fn expect_inherited_from(&mut self, name: &str, says: &str) {
        self.go_to("auth");
        self.0
            .expect(says, |tree| tree.text("http-auth-inherited").is_some_and(|said| said.contains(name)));
    }

    /// The auth's secret reads so.
    pub fn expect_secret(&mut self, secret: &str, says: &str) {
        self.0
            .expect(says, |tree| tree.find("http-auth-secret").and_then(Node::value) == Some(secret));
    }

    /// The auth's secret is masked.
    pub fn expect_secret_masked(&mut self, secret: &str, says: &str) {
        self.0.expect(says, |tree| {
            tree.find("http-auth-secret")
                .and_then(Node::value)
                .is_some_and(|held| held != secret)
        });
    }

    /// The body is a JSON that reads, and the type it leaves as is said.
    pub fn expect_json_valid(&mut self, says: &str) {
        self.0.expect(says, |tree| {
            let sent_as = tree.text("http-body-type");
            tree.has("http-body-valid") && sent_as.is_some_and(|said| said.contains("application/json"))
        });
    }

    /// The query's variables that have no value are named.
    pub fn expect_missing_variable(&mut self, name: &str, says: &str) {
        self.0.expect(says, |tree| {
            tree.has("http-graphql-missing")
                && tree.texts("http-graphql-variable").iter().any(|it| it == name)
        });
    }

    /// The query lacks no variable.
    pub fn expect_no_missing_variable(&mut self, says: &str) {
        self.0
            .expect(says, |tree| tree.has("http-graphql-variables") && !tree.has("http-graphql-missing"));
    }

    /// The card pointed at says a variable's value.
    pub fn expect_variable_value(&mut self, value: &str, says: &str) {
        self.0
            .expect(says, |tree| tree.text("http-used-variable-value").as_deref() == Some(value));
    }

    /// The card pointed at says where the variable comes from.
    pub fn expect_variable_from(&mut self, place: &str, says: &str) {
        self.0.expect(says, |tree| {
            tree.text("http-used-variable-from").is_some_and(|said| said.contains(place))
        });
    }

    /// The card pointed at masks the variable's value.
    pub fn expect_variable_masked(&mut self, says: &str) {
        self.0.expect(says, |tree| {
            tree.text("http-used-variable-value")
                .is_some_and(|said| !said.is_empty() && said.chars().all(|it| it == '•'))
        });
    }

    /// A protected environment asks before it leaves.
    pub fn expect_asked_before_sending(&mut self, says: &str) {
        self.0
            .expect(says, |tree| tree.has("http-protected-confirm") && !tree.has("http-response-status"));
    }

    /// The script shown is this one.
    pub fn expect_script(&mut self, code: &str, says: &str) {
        self.0
            .expect(says, |tree| tree.find("http-script-code").and_then(Node::value) == Some(code));
    }

    /// Shows a part of the request, under « … » when the window is too narrow for its tab.
    fn go_to(&mut self, part: &str) {
        let tab = format!("http-section-{part}");
        let says = format!("the part « {part} » of the request");
        self.0.expect(&says, |tree| tree.has(&tab) || tree.has("http-section-more"));
        if self.0.tree().has(&tab) {
            self.0.click(&tab, &says);
        } else {
            self.0.click("http-section-more", "the parts left out");
            self.0.click(&format!("http-section-more-{part}"), &says);
        }
    }

    /// Types over what an editor of several lines holds.
    fn type_over(&mut self, id: &str, name: &str, text: &str) {
        self.0.take_keyboard(id, name);
        self.0.press(Shortcut::SelectAll);
        self.0.paste(text);
        self.0
            .expect(&format!("{name} is typed"), |tree| tree.find(id).and_then(Node::value) == Some(text));
    }
}

/// What the fields wearing `id` hold, in reading order.
fn values(tree: &Tree, id: &str) -> Vec<String> {
    let value = |node: &Node| node.value().unwrap_or_default().to_owned();
    tree.all(id).into_iter().map(value).collect()
}
