//! Internationalization and error handling for the Rust port of Haxball.

#![warn(missing_docs)]

use haxball_core::{ErrorCode, HaxError};
use serde::{Deserialize, Serialize};

// =============================================================================
// Language
// =============================================================================

/// Descriptive metadata for a language.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LanguageMetadata {
    /// Human-readable name of the language (e.g. `"English"`).
    pub name: String,
    /// Version of the language package.
    pub version: String,
    /// Author of the language package.
    pub author: String,
    /// Free-form description of the language.
    pub description: String,
}

impl Default for LanguageMetadata {
    fn default() -> Self {
        LanguageMetadata {
            name: "English".to_string(),
            version: "1.0.0".to_string(),
            author: "haxball-rust".to_string(),
            description: "English language".to_string(),
        }
    }
}

/// A complete language: abbreviation, text API and metadata.
///
/// Reference: `Language` from `languageTemplate.js`.
#[derive(Clone)]
pub struct Language {
    /// Abbreviation of the language (e.g. `"en"`, `"it"`).
    pub abbr: String,
    /// Language texts and mappings.
    pub api: LanguageApi,
    /// Descriptive metadata.
    pub metadata: LanguageMetadata,
}

/// API object of a language with the mappings of the error texts.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LanguageApi {
    /// Mapping from error code → text template.
    pub errors: ErrorTextMap,
}

/// Mapping from [`ErrorCode`] to its text template.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ErrorTextMap {
    /// List of `(code, template)` pairs.
    pub entries: Vec<(ErrorCode, String)>,
}

impl ErrorTextMap {
    /// Returns the text template associated with `code`, if present.
    pub fn get(&self, code: ErrorCode) -> Option<&str> {
        self.entries
            .iter()
            .find(|(c, _)| *c == code)
            .map(|(_, s)| s.as_str())
    }
}

impl Language {
    /// Creates a new language with abbreviation, metadata and API.
    pub fn new(abbr: &str, metadata: LanguageMetadata, api: LanguageApi) -> Self {
        Language {
            abbr: abbr.to_string(),
            api,
            metadata,
        }
    }

    /// Resolves a template by replacing the `{0}`, `{1}`, ... placeholders with `array`.
    pub fn resolve_text(&self, str_template: &str, array: &[&str]) -> String {
        let mut result = str_template.to_string();
        for (i, param) in array.iter().enumerate() {
            result = result.replace(&format!("{{{}}}", i), param);
        }
        result
    }
}

// Global current language
static CURRENT_LANGUAGE: OnceLock<RwLock<Option<Language>>> = OnceLock::new();

/// Sets the current global language used by [`HBError`].
pub fn set_current(language: Language) {
    *CURRENT_LANGUAGE
        .get_or_init(|| RwLock::new(None))
        .write()
        .unwrap() = Some(language);
}

/// Returns a copy of the current global language, if set.
pub fn current() -> Option<Language> {
    CURRENT_LANGUAGE
        .get()
        .and_then(|language| language.read().unwrap().clone())
}

// =============================================================================
// Errors
// =============================================================================

/// Alternate name for [`ErrorCode`] (name → integer mapping used by the API).
pub use haxball_core::ErrorCode as ErrorCodes;

/// Error produced by the API with a code and textual parameters.
///
/// Corresponds to `HBError` from `languageTemplate.js` / `api.js`.
#[derive(Debug, Clone)]
pub struct HBError {
    /// Error code.
    pub code: ErrorCode,
    /// Textual parameters interpolated into the template.
    pub params: Vec<String>,
}

impl HBError {
    /// Creates a new `HBError` with code and parameters.
    pub fn new(code: ErrorCode, params: Vec<String>) -> Self {
        HBError { code, params }
    }

    /// Returns the full description of the error using the current language.
    pub fn to_string(&self) -> String {
        if let Some(lang) = current() {
            if let Some(template) = lang.api.errors.get(self.code) {
                return lang.resolve_text(
                    template,
                    &self.params.iter().map(|s| s.as_str()).collect::<Vec<_>>(),
                );
            }
        }
        format!("Error {:?} with params {:?}", self.code, self.params)
    }
}

impl std::fmt::Display for HBError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.to_string())
    }
}

impl std::error::Error for HBError {}

impl From<HaxError> for HBError {
    fn from(err: HaxError) -> Self {
        HBError::new(err.code, err.params)
    }
}

// =============================================================================
// Callback
// Global functions to add/remove callbacks.
// =============================================================================

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, RwLock};

/// Metadata for an event: `{ params: Vec<String> }`.
#[derive(Debug, Clone, Default)]
pub struct EventMetadata {
    /// Names of the event parameters.
    pub params: Vec<String>,
}

type CallbackFn = Box<dyn Fn(Vec<String>) + Send + Sync>;

struct CallbackInner {
    callbacks: HashMap<String, Vec<CallbackFn>>,
    metadata: HashMap<String, EventMetadata>,
}

/// Global callback registry for events (`Callback` from `api.js`).
pub struct Callback {
    inner: Arc<Mutex<CallbackInner>>,
}

impl Default for Callback {
    fn default() -> Self {
        Callback::new()
    }
}

impl Callback {
    /// Creates an empty callback registry.
    pub fn new() -> Self {
        Callback {
            inner: Arc::new(Mutex::new(CallbackInner {
                callbacks: HashMap::new(),
                metadata: HashMap::new(),
            })),
        }
    }

    /// Creates all callbacks for a new event `event_name` (by convention capitalized).
    pub fn add(&self, event_name: &str, metadata: EventMetadata) {
        let mut inner = self.inner.lock().unwrap();
        inner.callbacks.insert(event_name.to_string(), Vec::new());
        inner.metadata.insert(event_name.to_string(), metadata);
    }

    /// Removes the callbacks created by [`Callback::add`].
    pub fn remove(&self, event_name: &str) {
        let mut inner = self.inner.lock().unwrap();
        inner.callbacks.remove(event_name);
        inner.metadata.remove(event_name);
    }

    /// Runs all callbacks registered for an event.
    pub fn trigger(&self, event_name: &str, params: Vec<String>) {
        let inner = self.inner.lock().unwrap();
        if let Some(cbs) = inner.callbacks.get(event_name) {
            for cb in cbs {
                cb(params.clone());
            }
        }
    }

    /// Registers a callback function for an event.
    pub fn on<F>(&self, event_name: &str, f: F)
    where
        F: Fn(Vec<String>) + Send + Sync + 'static,
    {
        let mut inner = self.inner.lock().unwrap();
        if let Some(cbs) = inner.callbacks.get_mut(event_name) {
            cbs.push(Box::new(f));
        }
    }
}

// =============================================================================
// English language built-in
// =============================================================================

/// Builds the default English language with the texts of all [`ErrorCode`]s.
pub fn english_language() -> Language {
    let metadata = LanguageMetadata {
        name: "English".to_string(),
        version: "1.0.0".to_string(),
        author: "haxball-rust".to_string(),
        description: "English language for haxball-rust".to_string(),
    };

    let mut entries = Vec::new();
    entries.push((ErrorCode::Success, "Success".to_string()));
    entries.push((ErrorCode::Unknown, "Unknown error: {0}".to_string()));
    entries.push((
        ErrorCode::ConnectionFailed,
        "Connection failed: {0}".to_string(),
    ));
    entries.push((ErrorCode::RoomFull, "Room is full".to_string()));
    entries.push((ErrorCode::RoomNotFound, "Room not found: {0}".to_string()));
    entries.push((
        ErrorCode::PasswordRequired,
        "Password required for room: {0}".to_string(),
    ));
    entries.push((
        ErrorCode::WrongPassword,
        "Wrong password for room: {0}".to_string(),
    ));
    entries.push((
        ErrorCode::RecaptchaRequired,
        "Recaptcha required for room: {0}".to_string(),
    ));
    entries.push((ErrorCode::InvalidToken, "Invalid token: {0}".to_string()));
    entries.push((
        ErrorCode::Banned,
        "You are banned from this room".to_string(),
    ));
    entries.push((ErrorCode::Desync, "Desync detected".to_string()));
    entries.push((ErrorCode::InvalidState, "Invalid state: {0}".to_string()));
    entries.push((
        ErrorCode::NotImplemented,
        "Not implemented: {0}".to_string(),
    ));
    entries.push((ErrorCode::IoError, "IO error: {0}".to_string()));
    entries.push((
        ErrorCode::SerializationError,
        "Serialization error: {0}".to_string(),
    ));

    let api = LanguageApi {
        errors: ErrorTextMap { entries },
    };

    Language::new("en", metadata, api)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resolve_text() {
        let lang = english_language();
        let result = lang.resolve_text("Hello {0}, welcome to {1}", &["Alice", "Haxball"]);
        assert_eq!(result, "Hello Alice, welcome to Haxball");
    }

    #[test]
    fn test_hb_error_to_string() {
        set_current(english_language());
        let err = HBError::new(ErrorCode::RoomNotFound, vec!["ROOM_ID".to_string()]);
        assert!(err.to_string().contains("ROOM_ID"));
    }
}
