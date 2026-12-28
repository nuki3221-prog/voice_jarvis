use std::{collections::HashMap, path::PathBuf, sync::Arc};
use serde::{Serialize, Deserialize};
use parking_lot::RwLock;

#[derive(Serialize, Deserialize, Debug)]
pub struct JCommandsList {
    #[serde(skip)]
    pub path: PathBuf,

    // how the pack is called in the lists of commands
    #[serde(default)]
    pub title: HashMap<String, String>,
    #[serde(default)]
    pub icon: String,

    pub commands: Vec<JCommand>,
}



#[derive(Serialize, Deserialize, Debug)]
pub struct JCommand {
    pub id: String,

    // Available command types are: "lua", "ahk", "cli", "voice", "terminate", "stop_chaining"
    #[serde(rename = "type")]
    pub cmd_type: String,
    
    #[serde(default)]
    pub description: String,
    
    // for "ahk" type
    #[serde(default)]
    pub exe_path: String,
    #[serde(default)]
    pub exe_args: Vec<String>,
    
    // for "cli" type
    #[serde(default)]
    pub cli_cmd: String,
    #[serde(default)]
    pub cli_args: Vec<String>,
    
    // #[serde(default)]
    // pub sounds: Vec<String>,

    // for "lua" type
    #[serde(default)]
    pub script: String,

    // Lua sandbox level: "minimal", "standard", "full"
    // basically this is an access level
    #[serde(default)]
    pub sandbox: String,

    // Script timeout in milliseconds (default 10000 = 10s)
    #[serde(default = "default_timeout")]
    pub timeout: u64,

    // Multi-language sounds
    #[serde(default)]
    pub sounds: HashMap<String, Vec<String>>,

    // Multi-language phrases
    #[serde(default)]
    pub phrases: HashMap<String, Vec<String>>,

    // How the recognizer writes the phrases with the words it does not know:
    // "discord" is heard as "discomfort". Matched like phrases, never shown
    #[serde(default)]
    pub heard: HashMap<String, Vec<String>>,

    // What the command is for, in the words people use. Read by the model that looks for the meaning
    #[serde(default)]
    pub means: HashMap<String, String>,

    // "ещё" does the command again, and so does "ещё" with these words: "ещё тише"
    #[serde(default)]
    pub again: HashMap<String, Vec<String>>,

    // The script says by its exit code whether it has worked
    #[serde(default)]
    pub wait: bool,

    // Dangerous command: only its own phrases run it, not the similar ones
    #[serde(default)]
    pub exact: bool,

    // Slot definitions: slot_name -> how to extract it
    #[serde(default)]
    pub slots: HashMap<String, SlotDefinition>,

    // CACHE
    #[serde(skip, default)]
    sounds_cache: RwLock<HashMap<String, Arc<Vec<String>>>>,
    
    #[serde(skip, default)]
    phrases_cache: RwLock<HashMap<String, Arc<Vec<String>>>>,
}

fn default_timeout() -> u64 {
    crate::config::DEFAULT_LUA_TIMEOUT
}

// custom Clone 
impl Clone for JCommand {
    fn clone(&self) -> Self {
        Self {
            id: self.id.clone(),

            cmd_type: self.cmd_type.clone(),
            description: self.description.clone(),

            exe_path: self.exe_path.clone(),
            exe_args: self.exe_args.clone(),

            cli_cmd: self.cli_cmd.clone(),
            cli_args: self.cli_args.clone(),

            script: self.script.clone(),
            sandbox: self.sandbox.clone(),
            timeout: self.timeout.clone(),

            sounds: self.sounds.clone(),
            phrases: self.phrases.clone(),
            heard: self.heard.clone(),
            means: self.means.clone(),
            again: self.again.clone(),
            wait: self.wait,
            exact: self.exact,

            slots: self.slots.clone(),

            // empty caches for cloned instance
            sounds_cache: RwLock::new(HashMap::new()),
            phrases_cache: RwLock::new(HashMap::new()),
        }
    }
}

impl JCommandsList {
    // "🌐 Браузер", or the folder name if the pack has no title
    pub fn display_title(&self, lang: &str) -> String {
        let title = self.title.get(lang).or_else(|| self.title.get("en")).cloned()
            .or_else(|| self.path.file_name().map(|n| n.to_string_lossy().to_string()))
            .unwrap_or_default();
        format!("{} {}", self.icon, title).trim().to_string()
    }
}

impl JCommand {
    // name of the first {slot} in the text. "{Tab}" is a key, slots are in lower case
    pub(super) fn placeholder(text: &str) -> Option<&str> {
        text.split('{').skip(1)
            .filter_map(|part| part.split_once('}').map(|(name, _)| name))
            .find(|name| ["number", "text"].contains(name))
    }

    // cannot be run by a button: something has to be said, like the volume level
    pub fn needs_words(&self) -> bool {
        self.exe_args.iter().any(|arg| Self::placeholder(arg).is_some())
    }

    // may be done several times in a row
    pub fn repeats(&self) -> bool {
        self.again.contains_key("ru")
    }

    pub fn again_words(&self) -> &[String] {
        self.again.get("ru").map(|w| w.as_slice()).unwrap_or(&[])
    }

    // misheard variants exist only for the language they were made for
    pub fn get_heard(&self, lang: &str) -> &[String] {
        self.heard.get(lang).map(|h| h.as_slice()).unwrap_or(&[])
    }

    // get phrases for current language
    pub fn get_phrases(&self, lang: &str) -> Arc<Vec<String>> {
        if let Some(cached) = self.phrases_cache.read().get(lang) {
            return Arc::clone(cached);
        }
        
        let result = Arc::new(self.resolve_localized(&self.phrases, lang));
        self.phrases_cache.write().insert(lang.to_string(), Arc::clone(&result));
        
        result
    }

    // get all phrases (for backwards compat)
    pub fn get_all_phrases(&self) -> Vec<String> {
        self.phrases.values().flatten().cloned().collect()
    }

    // get sounds for current language
    pub fn get_sounds(&self, lang: &str) -> Arc<Vec<String>> {
        if let Some(cached) = self.sounds_cache.read().get(lang) {
            return Arc::clone(cached);
        }
        
        let result = Arc::new(self.resolve_localized(&self.sounds, lang));
        self.sounds_cache.write().insert(lang.to_string(), Arc::clone(&result));
        
        result
    }

    // get all sounds (for backwards compat)
    pub fn get_all_sounds(&self) -> Vec<String> {
        self.sounds.values().flatten().cloned().collect()
    }


    // shared fallback
    fn resolve_localized(&self, map: &HashMap<String, Vec<String>>, lang: &str) -> Vec<String> {
        // exact match
        if let Some(values) = map.get(lang) {
            return values.clone();
        }

        // fallback to "en"
        if lang != "en" {
            if let Some(values) = map.get("en") {
                return values.clone();
            }
        }

        // fallback to first available
        map.values().next().cloned().unwrap_or_default()
    }
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct SlotDefinition {
    // Entity label for GLiNER (e.g. "city name", "song title", "number")
    // This is a free-form description - GLiNER matches it semantically
    #[serde(default)]
    pub entity: String,

    // Optional: fallback context words for template-based extraction
    // e.g. ["in", "for", "at"] for a city slot
    #[serde(default)]
    pub context: Vec<String>,
}

// Extracted slot value passed to commands
#[derive(Debug, Clone, Serialize)]
#[serde(untagged)]
pub enum SlotValue {
    Text(String),
    Number(f64),
}