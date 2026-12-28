use std::{collections::HashMap, path::PathBuf};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceConfig {

    #[serde(skip)]
    pub path: PathBuf,
    
    pub voice: VoiceMeta,

    // Multi-language reactions
    pub reactions: HashMap<String, VoiceReactions>,

    // folders with the lines for a command sound: ok = ["Done"] is used for ok1, ok2...
    #[serde(default)]
    pub sounds: HashMap<String, HashMap<String, Vec<String>>>,

    // folder with special lines for one command: houdini_open = "Houdini"
    #[serde(default)]
    pub commands: HashMap<String, HashMap<String, String>>,

    // folders with remarks the assistant makes himself: memory_full = ["Memory"]
    #[serde(default)]
    pub events: HashMap<String, HashMap<String, Vec<String>>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceMeta {
    pub id: String,
    pub name: String,

    #[serde(default)]
    pub author: String,

    pub languages: Vec<String>,

    // commands answered without jokes, by the beginning of the id
    #[serde(default)]
    pub serious: Vec<String>,

    // subfolders with sarcastic and dark lines
    #[serde(default)]
    pub sarcastic: String,
    #[serde(default)]
    pub dark: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct VoiceReactions {
    // app startup (time-based or generic)
    #[serde(default)]
    pub greet: Vec<String>,

    #[serde(default)]
    pub greet_morning: Vec<String>,
    #[serde(default)]
    pub greet_day: Vec<String>,
    #[serde(default)]
    pub greet_evening: Vec<String>,
    #[serde(default)]
    pub greet_night: Vec<String>,
    
    // wake word detected
    #[serde(default)]
    pub reply: Vec<String>,
    // the short ones of them, heard most of the time
    #[serde(default)]
    pub reply_short: Vec<String>,

    // command executed
    #[serde(default)]
    pub ok: Vec<String>,
    
    // command not found
    #[serde(default)]
    pub not_found: Vec<String>,

    // thank you
    #[serde(default)]
    pub thanks: Vec<String>,
    
    // error
    #[serde(default)]
    pub error: Vec<String>,
    
    // shutdown
    #[serde(default)]
    pub goodbye: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
pub enum Reaction {
    Greet,      // app startup
    Reply,      // wake word detected
    Ok,         // command executed
    NotFound,
    Thanks,
    Error,
    Goodbye,
}
